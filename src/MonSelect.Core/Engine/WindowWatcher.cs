using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using MonSelect.Core.Win32;

namespace MonSelect.Core.Engine;

/// <summary>
/// Dueño del hook de ventanas y de la cola que serializa toda mutación de
/// ventanas. Corre en DOS hilos con roles estrictamente separados:
///
///  - el hilo del hook (<see cref="Pump"/>) sólo tiene el message pump que
///    <c>SetWinEventHook(WINEVENT_OUTOFCONTEXT)</c> necesita para entregar
///    callbacks. Nunca ejecuta código que pueda tocar una ventana ajena.
///  - el hilo de colocación (<see cref="RunPlacementLoop"/>) consume una cola
///    y ahí sí corren <see cref="WindowAppeared"/> y todo lo que llega por
///    <see cref="Post"/>: placement, retries, <c>WindowPlacer.Revert</c>, etc.
///
/// Por qué están separados (hallazgo, no está en el spec original — ver
/// docs/superpowers/findings/f1-acceptance.md y el commit que introdujo esto):
/// <c>SetWindowPos</c>/<c>SetWindowPlacement</c> contra una ventana de OTRO
/// proceso son llamadas síncronas que Windows resuelve enviando mensajes
/// (WM_WINDOWPOSCHANGING/...) a la cola de esa ventana y esperando la
/// respuesta. Si el proceso dueño de esa ventana está momentáneamente
/// ocupado (o colgado), la llamada no vuelve hasta que esa cola se despeje —
/// sin timeout. El primer intento de cada colocación corre síncrono (el
/// primer retry_ms suele ser 0, y <c>Task.CompletedTask</c> no suspende el
/// await), así que si esto corriera en el mismo hilo que <c>GetMessageW</c>
/// del hook, una sola ventana lenta bloquearía la entrega de CUALQUIER
/// evento nuevo — el proceso queda "Responding: True" pero deja de procesar
/// ventanas, sin excepción y sin señal, hasta que esa llamada vuelve (si
/// vuelve). Se reprodujo de forma controlada con una ventana que duerme
/// adentro de WM_WINDOWPOSCHANGING: con el hook y el placement en el mismo
/// hilo, el log deja de crecer por completo mientras dura el bloqueo.
///
/// El spec (sección 4.2) dice "un único hilo dueño de las ventanas, y ese
/// mismo thread ejecuta el placement". Esta clase sigue garantizando la
/// parte que importa de esa regla — un solo hilo ejecuta placement, así que
/// dos colocaciones contra la misma ventana nunca se interleavean y un retry
/// no compite contra sí mismo — pero ya NO es el hilo del hook. Esa mitad de
/// la frase original está mal: acoplar hook y placement es exactamente lo
/// que produce el cuelgue.
/// </summary>
public sealed class WindowWatcher : IDisposable
{
    private const uint WM_QUIT_PUMP = 0x0400 + 2;

    private readonly BlockingCollection<Action> _placementQueue = new();
    private readonly ManualResetEventSlim _hookReady = new(false);

    private Thread? _hookThread;
    private Thread? _placementThread;
    private uint _hookThreadId;

    /// <summary>
    /// Un hook por evento, no uno solo. <c>SetWinEventHook</c> toma un RANGO
    /// (eventMin..eventMax), no una lista: pedir
    /// <c>SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_OBJECT_SHOW)</c>
    /// —0x0003 a 0x8002— engancha los 32.768 ids que hay en el medio, con
    /// <c>EVENT_OBJECT_CREATE</c> (0x8000) entre ellos. Eso tenía dos
    /// consecuencias, las dos malas:
    ///
    ///  - las reglas se evaluaban en CREATE, ANTES de que la app escriba su
    ///    título, así que toda entrada del log salía con la columna de título
    ///    vacía y una regla con <c>title:</c> no podía matchear en ese momento;
    ///  - en CREATE la ventana todavía no fue mostrada, y aplicarle
    ///    <c>state: maximized</c> implica <c>SW_MAXIMIZE</c>, que la HACE
    ///    visible. MonSelect llegó a mostrar ventanas auxiliares que su app
    ///    nunca quiso mostrar (el <c>Frame("PopupMessageWindow")</c> que Java
    ///    realiza con addNotify() para el icono de bandeja), y a maximizar el
    ///    widget del menú contextual de una app Electron, que comparte la clase
    ///    <c>Chrome_WidgetWin_1</c> con su ventana principal.
    ///
    /// Medido en el equipo del usuario: 34k-53k entradas de log por día con el
    /// rango, y 61 de 61 aplicaciones de la regla "claude" cayeron sobre
    /// ventanas sin título.
    /// </summary>
    private readonly nint[] _hooks = new nint[3];

    private int _disposed;

    // Windows deja de invocar un hook out-of-context que alguna vez tardó
    // demasiado, y no lo desinstala ni avisa: el proceso sigue vivo, el pump
    // sigue bombeando, y no llega ni un evento más. Diagnosticado con un volcado
    // del proceso colgado: ningún hilo bloqueado, hook mudo. La única defensa
    // es re-armarlo cuando lleva demasiado tiempo callado.
    private const uint WatchdogIntervalMs = 60_000;

    // 30 s alcanzaban cuando el hook enganchaba un rango entero de eventos y
    // llegaban decenas de miles por día: cualquier silencio de esa duración era
    // anormal. Ahora sólo llegan FOREGROUND, SHOW y DESTROY, y cinco minutos sin
    // abrir, cerrar ni cambiar de ventana es un escritorio en uso normal —
    // alguien leyendo. Con el umbral viejo el watchdog re-armaría el hook cada
    // minuto sin motivo, y cada re-armado es una ventana (chica, pero real)
    // donde un evento se pierde. El precio de subirlo es que un hook realmente
    // mudo tarda hasta cinco minutos en revivir, en vez de treinta segundos.
    private const long HookSilenceThresholdMs = 300_000;
    private long _lastEventTicks;

    // El delegate se guarda en un campo para que el GC no lo mueva ni lo
    // recolecte: si eso pasa, el hook muere con una violación de acceso que no
    // deja rastro útil.
    private NativeMethods.WinEventProc? _callback;
    private GCHandle _callbackHandle;

    /// <summary>Se dispara en el hilo de colocación, con el hwnd de la ventana que apareció.</summary>
    public event Action<nint>? WindowAppeared;

    /// <summary>
    /// Se dispara en el hilo de colocación cuando Windows destruye una ventana.
    /// Existe para que nadie tenga que adivinar cuándo un hwnd dejó de ser
    /// válido: los valores de hwnd se RECICLAN, así que cualquier conjunto que
    /// los guarde (ver <c>RuleEngine.Forget</c>) miente en cuanto uno se reusa.
    /// El manejador tiene que ser O(1) y no tocar ventanas: estos eventos llegan
    /// con la misma frecuencia con la que se abren y cierran, y comparten la
    /// cola con las colocaciones.
    /// </summary>
    public event Action<nint>? WindowDestroyed;

    public void Start()
    {
        if (_hookThread is not null)
            throw new InvalidOperationException("El watcher ya está corriendo.");

        _placementThread = new Thread(RunPlacementLoop)
        {
            IsBackground = true,
            Name = "MonSelect.PlacementWorker",
        };
        _placementThread.Start();

        _hookThread = new Thread(Pump) { IsBackground = true, Name = "MonSelect.WindowWatcher" };
        _hookThread.SetApartmentState(ApartmentState.STA);
        _hookThread.Start();
        _hookReady.Wait();

    }

    /// <summary>
    /// Encola trabajo en el hilo de colocación — el mismo que procesa
    /// <see cref="WindowAppeared"/> — para que toda mutación de ventanas quede
    /// serializada contra el mismo dueño.
    /// </summary>
    public void Post(Action work) => _placementQueue.Add(work);

    private void RunPlacementLoop()
    {
        foreach (var work in _placementQueue.GetConsumingEnumerable())
            RunSafely(work);
    }

    private void Pump()
    {
        _hookThreadId = NativeMethods.GetCurrentThreadId();

        _callback = OnWinEvent;
        _callbackHandle = GCHandle.Alloc(_callback);

        InstallHooks();
        Interlocked.Exchange(ref _lastEventTicks, Environment.TickCount64);
        var watchdogTimer = NativeMethods.SetTimer(0, 0, WatchdogIntervalMs, 0);

        _hookReady.Set();

        while (NativeMethods.GetMessageW(out var msg, 0, 0, 0) > 0)
        {
            if (msg.message == WM_QUIT_PUMP)
                break;

            if (msg.message == NativeMethods.WM_TIMER)
            {
                RearmHookIfSilent();
                continue;
            }

            NativeMethods.TranslateMessage(ref msg);
            NativeMethods.DispatchMessageW(ref msg);
        }

        if (watchdogTimer != 0)
            NativeMethods.KillTimer(0, watchdogTimer);

        UnhookAll();
    }

    private void InstallHooks()
    {
        _hooks[0] = InstallHook(NativeMethods.EVENT_SYSTEM_FOREGROUND);
        _hooks[1] = InstallHook(NativeMethods.EVENT_OBJECT_SHOW);
        _hooks[2] = InstallHook(NativeMethods.EVENT_OBJECT_DESTROY);
    }

    /// <summary>
    /// Un único evento: eventMin y eventMax iguales. Ver el comentario de
    /// <see cref="_hooks"/> para por qué no se piden los dos con un solo hook.
    /// </summary>
    private nint InstallHook(uint eventId) => NativeMethods.SetWinEventHook(
        eventId,
        eventId,
        0,
        _callback!,
        0,
        0,
        NativeMethods.WINEVENT_OUTOFCONTEXT | NativeMethods.WINEVENT_SKIPOWNPROCESS);

    private void UnhookAll()
    {
        for (var i = 0; i < _hooks.Length; i++)
        {
            if (_hooks[i] != 0)
                NativeMethods.UnhookWinEvent(_hooks[i]);

            _hooks[i] = 0;
        }
    }

    /// <summary>
    /// Corre en el hilo del hook, que es el único que puede desinstalarlo.
    /// Re-armar es barato; el costo de no hacerlo es que MonSelect deja de
    /// funcionar en silencio hasta que alguien lo reinicia a mano.
    /// </summary>
    private void RearmHookIfSilent()
    {
        var silentMs = Environment.TickCount64 - Interlocked.Read(ref _lastEventTicks);

        if (silentMs < HookSilenceThresholdMs)
            return;

        UnhookAll();
        InstallHooks();
        Interlocked.Exchange(ref _lastEventTicks, Environment.TickCount64);

        Console.Error.WriteLine($"[watcher] hook re-armado tras {silentMs} ms sin eventos.");
    }

    private void OnWinEvent(
        nint hook, uint eventType, nint hwnd, int idObject, int idChild, uint thread, uint time)
    {
        // Sólo interesa la ventana en sí, no sus controles hijos.
        if (idObject != NativeMethods.OBJID_WINDOW || idChild != NativeMethods.CHILDID_SELF)
            return;

        // La destrucción se resuelve antes del chequeo de abajo: para cuando
        // llega el evento la ventana YA no existe, así que IsWindow devuelve
        // false y el filtro de "ventana viva" se lo comería justo a él — que es
        // el único evento que sirve precisamente porque la ventana murió.
        if (eventType == NativeMethods.EVENT_OBJECT_DESTROY)
        {
            if (hwnd == 0)
                return;

            Interlocked.Exchange(ref _lastEventTicks, Environment.TickCount64);
            _placementQueue.Add(() => WindowDestroyed?.Invoke(hwnd));
            return;
        }

        if (hwnd == 0 || !NativeMethods.IsWindow(hwnd))
            return;

        // Este callback corre en el hilo del hook: encolar y volver ya mismo es
        // obligatorio. Nada de lo que cuelga de WindowAppeared puede ejecutarse
        // acá — ver el comentario de clase.
        Interlocked.Exchange(ref _lastEventTicks, Environment.TickCount64);
        _placementQueue.Add(() => WindowAppeared?.Invoke(hwnd));
    }

    /// <summary>
    /// Una excepción que escape al trabajo encolado mata el hilo de colocación
    /// y con él todo MonSelect, sin dejar rastro. Se traga acá y se registra.
    /// </summary>
    private static void RunSafely(Action work)
    {
        try
        {
            work();
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[watcher] excepción no manejada: {ex}");
        }
    }

    public void Dispose()
    {
        // Seguro llamar dos veces: la segunda vez no vuelve a postear el quit, ni
        // a hacer Join, ni a liberar el GCHandle.
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
            return;

        if (_hookThreadId != 0)
            NativeMethods.PostThreadMessageW(_hookThreadId, WM_QUIT_PUMP, 0, 0);

        _placementQueue.CompleteAdding();

        // UnhookWinEvent sólo corre en Pump(), después de que el loop de mensajes
        // termina. Hasta que eso pase, el hook sigue instalado y Windows puede seguir
        // sosteniendo un puntero al delegate. Si el hilo no confirma su salida, NO
        // liberamos el GCHandle: liberarlo igual dejaría el delegate recolectable
        // mientras el hook sigue activo, exactamente la violación de acceso sin rastro
        // que el GCHandle existe para evitar. Perder el handle hasta que el proceso
        // termine cuesta unos bytes; liberarlo antes de tiempo cuesta un crash.
        var hookExited = _hookThread is null || _hookThread.Join(TimeSpan.FromSeconds(2));

        if (hookExited)
        {
            if (_callbackHandle.IsAllocated)
                _callbackHandle.Free();
        }
        else
        {
            Console.Error.WriteLine(
                "[watcher] el hilo del hook no terminó a tiempo; se retiene el GCHandle del callback a propósito.");
        }

        // El hilo de colocación puede estar bloqueado adentro de un SetWindowPos
        // contra una ventana ajena que nunca vuelve; no vale la pena esperarlo
        // más que esto — es background y el proceso va a terminar de todos modos.
        _placementThread?.Join(TimeSpan.FromSeconds(2));

        _hookReady.Dispose();
        _placementQueue.Dispose();
    }
}
