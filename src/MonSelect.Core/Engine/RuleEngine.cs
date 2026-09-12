using MonSelect.Core.Monitors;
using MonSelect.Core.Rules;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

namespace MonSelect.Core.Engine;

/// <summary>
/// Orquesta el camino completo: describir la ventana, elegir la regla,
/// resolver el monitor, calcular el destino, aplicarlo y reintentar.
/// </summary>
public sealed class RuleEngine(
    IWindowDescriber probe,
    MonitorRegistry monitors,
    WindowPlacer placer,
    RetryScheduler retries,
    ApplyLog log)
{
    private readonly Lock _gate = new();
    private RuleSet _set = RuleSet.Empty;

    /// <summary>
    /// Ventanas ya vistas por reglas con apply: first, por instancia de proceso.
    ///
    /// La clave lleva el instante de arranque además del pid porque Windows
    /// recicla pids: sin eso, cerrar la app y volver a abrirla podía caer en un
    /// pid ya anotado, y la regla ignoraba la ventana nueva para siempre — sin
    /// error, sin línea de log que lo explique.
    /// </summary>
    private readonly HashSet<(string RuleName, uint Pid, long StartTicks)> _firstSeen = new();

    /// <summary>Próximo índice de monitor para cada regla con apply: rotate.</summary>
    private readonly Dictionary<string, int> _rotation = new();

    /// <summary>
    /// Ventanas que estamos tratando ahora mismo. Nuestro propio SetWindowPos
    /// dispara eventos que volverían a entrar acá.
    /// </summary>
    private readonly HashSet<nint> _inFlight = new();

    /// <summary>
    /// Ventanas ya colocadas. Una regla se aplica cuando la ventana aparece, no
    /// cada vez que el usuario la toca: EVENT_SYSTEM_FOREGROUND se dispara con
    /// cada cambio de foco, y sin esto MonSelect devuelve la ventana a su sitio
    /// apenas la movés, con lo que no se puede reacomodar nada a mano.
    /// </summary>
    private readonly HashSet<nint> _placed = new();

    public void UpdateRules(RuleSet set)
    {
        lock (_gate)
        {
            _set = set;
            _rotation.Clear();
            // Config nueva: las ventanas ya colocadas pueden querer otro destino.
            _placed.Clear();
            // Un reload es una decisión nueva del usuario: una regla first no
            // puede seguir ignorando procesos vivos por lo que pasó antes de guardar.
            _firstSeen.Clear();
        }
    }

    public async Task ApplyAllAsync(IEnumerable<nint> handles, CancellationToken ct)
    {
        foreach (var handle in handles)
        {
            if (ct.IsCancellationRequested)
                return;

            await HandleAsync(handle, ct, force: true).ConfigureAwait(false);
        }
    }

    /// <param name="force">
    /// Reaplica aunque la ventana ya haya sido colocada. Lo usa "aplicar reglas
    /// ahora"; el camino automático nunca fuerza.
    /// </param>
    public async Task<ApplyResult> HandleAsync(nint handle, CancellationToken ct, bool force = false)
    {
        lock (_gate)
        {
            if (!_inFlight.Add(handle))
                return ApplyResult.Ignored;

            if (!force && _placed.Contains(handle))
            {
                _inFlight.Remove(handle);
                return ApplyResult.Ignored;
            }
        }

        try
        {
            return await HandleCoreAsync(handle, ct).ConfigureAwait(false);
        }
        finally
        {
            lock (_gate)
                _inFlight.Remove(handle);
        }
    }

    private async Task<ApplyResult> HandleCoreAsync(nint handle, CancellationToken ct)
    {
        // info/rule quedan visibles en el catch para que la entrada de error
        // lleve el título y la regla, si ya se habían resuelto antes de fallar.
        WindowInfo? info = null;
        Rule? rule = null;

        try
        {
            info = probe.Describe(handle);
            if (info is null)
                return ApplyResult.NoMatch;

            // Las reglas matchean por exe + class, y eso no distingue la
            // ventana principal de las auxiliares que su framework crea:
            // Chrome_WidgetWin_1 es la clase de TODO widget top-level de
            // Chromium —el menú del icono de bandeja incluido— y SunAwtFrame la
            // de todo java.awt.Frame. Sin este filtro una regla escrita para la
            // ventana principal le pega a todas. Ver StyleMath.IsApplicationWindow.
            //
            // No se loguea. Estas ventanas aparecen de a decenas por minuto y
            // una línea por cada una tapa el log justo cuando hace falta leerlo.
            if (!info.IsApplicationWindow)
                return ApplyResult.Ignored;

            RuleSet set;
            lock (_gate)
                set = _set;

            rule = RuleMatcher.FirstMatch(set.Rules, info);
            if (rule is null)
                return Record(info, null, ApplyResult.NoMatch, 0, null);

            return await ApplyRuleToWindowAsync(info, rule, set, ct).ConfigureAwait(false);
        }
        catch (Exception ex) when (ex is not OperationCanceledException)
        {
            // Sin esto, una excepción de cualquier paso (probe, matcher, resolve,
            // compute, placer o retries) se va como fire-and-forget desde el hook
            // thread y ApplyLog no muestra nada: el único lugar donde el usuario
            // puede ver por qué una ventana no se movió queda en blanco.
            // "error:" distingue esto de un Resisted normal por no asentarse.
            var title = info?.Title ?? string.Empty;
            log.Add(new ApplyEntry(
                DateTimeOffset.Now, handle, title, rule?.Name, ApplyResult.Resisted, 0,
                $"error: {ex.GetType().Name}: {ex.Message}"));
            return ApplyResult.Resisted;
        }
    }

    /// <summary>
    /// Aplica una regla concreta a las ventanas abiertas que matcheen, sin pasar
    /// por la prioridad del resto del ruleset ni por el gate de "ya colocada".
    /// Lo usa el botón "Probar esta regla" de la GUI: el usuario quiere ver el
    /// efecto de ESA regla puntual, no el resultado que ganaría bajo first-match
    /// si hay otra regla antes en el archivo. Debe correr en el hilo dueño de la
    /// mutación de ventanas — ver <c>Bootstrap.Post</c>.
    /// </summary>
    /// <returns>Cuántas ventanas quedaron aplicadas (Settled).</returns>
    public async Task<int> ApplyRuleAsync(Rule rule, IEnumerable<nint> handles, CancellationToken ct)
    {
        RuleSet set;
        lock (_gate)
            set = _set;

        var applied = 0;

        foreach (var handle in handles)
        {
            if (ct.IsCancellationRequested)
                break;

            bool acquired;
            lock (_gate)
                acquired = _inFlight.Add(handle);

            if (!acquired)
                continue;

            try
            {
                // Mismo filtro que el camino automático: "probar esta regla"
                // no puede ser la puerta por la que se cuela una ventana
                // auxiliar. Ver HandleCoreAsync.
                var info = probe.Describe(handle);
                if (info is null || !info.IsApplicationWindow || !RuleMatcher.Matches(rule, info))
                    continue;

                var result = await ApplyRuleToWindowAsync(info, rule, set, ct).ConfigureAwait(false);
                if (result == ApplyResult.Applied)
                    applied++;
            }
            catch (Exception ex) when (ex is not OperationCanceledException)
            {
                log.Add(new ApplyEntry(
                    DateTimeOffset.Now, handle, string.Empty, rule.Name, ApplyResult.Resisted, 0,
                    $"error: {ex.GetType().Name}: {ex.Message}"));
            }
            finally
            {
                lock (_gate)
                    _inFlight.Remove(handle);
            }
        }

        return applied;
    }

    /// <summary>
    /// El tramo común entre el camino automático y "probar esta regla": resolver
    /// alias, monitor, calcular destino, aplicar con retry y loguear.
    /// </summary>
    private async Task<ApplyResult> ApplyRuleToWindowAsync(
        WindowInfo info, Rule rule, RuleSet set, CancellationToken ct)
    {
        var startTicks = probe.StartTicksOf(info.ProcessId);

        if (rule.Apply == ApplyMode.First)
        {
            lock (_gate)
            {
                if (!_firstSeen.Add((rule.Name, info.ProcessId, startTicks)))
                    return Record(info, rule, ApplyResult.Ignored, 0, "ya se colocó la primera ventana");
            }
        }

        var alias = NextAlias(rule);
        if (!set.Monitors.TryGetValue(alias, out var declared))
            return Record(info, rule, ApplyResult.Skipped, 0,
                $"el alias '{alias}' no está declarado en el bloque monitors");

        var resolution = monitors.ResolveDetailed(
            new MonitorId(declared.Path), rule.IfMissing, info.Bounds);
        var monitor = resolution.Monitor;
        if (monitor is null)
            return Record(info, rule, ApplyResult.Skipped, 0,
                $"el monitor '{alias}' no está conectado y la política es {rule.IfMissing}");

        var target = PlacementCalculator.Compute(
            monitor, rule.Place.State, rule.Place.Rect, info.Bounds, set.RectSpace);

        // Bleed explícito (incluido 0, "nunca compensar") pisa la medición;
        // "auto" (null) mide contra la ventana real una sola vez, antes del
        // primer intento — la medición no cambia entre reintentos porque el
        // borde que dibuja la app es parte de su chrome, no de su contenido.
        var bleed = rule.Bleed ?? probe.MeasureContentInset(info.Handle);

        // El placer pide el rect expandido por el bleed, así que la ventana
        // queda a propósito bleed px más grande que el rect de la regla: es lo
        // que hace que su CONTENIDO caiga donde la regla dice. Lo que hay que
        // esperar entonces son esos bounds expandidos. Comparar contra el rect
        // pelado no coincidía nunca y toda regla con bleed agotaba los cuatro
        // reintentos para reportar "Resisted" con la ventana perfecta.
        //
        // Sólo Normal. Los otros tres estados no colocan por rect: Borderless y
        // Maximized se aplican con showCmd Maximized y los bounds finales los
        // decide Windows (el bleed ahí sólo toca el rect de restauración, que no
        // se compara), y Minimized manda un rect vacío que significa "no hay
        // nada observable que comparar" — expandirlo lo haría no-vacío y el
        // retry empezaría a comparar bounds de una ventana minimizada.
        var expected = rule.Place.State == WindowState.Normal
            ? WindowPlacer.ExpandForBleed(target.ExpectedBounds, bleed)
            : target.ExpectedBounds;

        var outcome = await retries.RunAsync(
            info.Handle,
            rule.EffectiveRetryMs,
            expected,
            () => placer.Apply(info.Handle, info.ProcessId, startTicks, target, bleed),
            ct,
            rule.Place.State,
            monitor.Bounds).ConfigureAwait(false);

        var detail = $"{monitor.GdiName} {rule.Place.State}";

        // El path guardado no es el que Windows usa hoy para este panel — pasa
        // al reinstalar el driver de video. Se dice explícitamente porque es la
        // diferencia entre "todo normal" y "la config quedó vieja y la está
        // salvando el match por panel+UID"; MonitorPathHealer la pone al día en
        // el próximo reload.
        if (resolution.Match == MonitorMatch.StableKey)
            detail += $"; resuelto por panel+UID, el path de '{alias}' quedó viejo";

        if (!outcome.Settled && outcome.Observed.Count > 0)
            detail += $"; último rect observado {outcome.Observed[^1]}";

        // Colocada. No se vuelve a tocar hasta que la config cambie o el
        // usuario pida "aplicar reglas ahora".
        lock (_gate)
            _placed.Add(info.Handle);

        return Record(
            info, rule,
            outcome.Settled ? ApplyResult.Applied : ApplyResult.Resisted,
            outcome.Attempts, detail);
    }

    /// <summary>Para Rotate devuelve el siguiente monitor de la lista; si no, el primero.</summary>
    private string NextAlias(Rule rule)
    {
        var aliases = rule.Place.MonitorAliases;
        if (aliases.Count == 0)
            return string.Empty;

        if (rule.Apply != ApplyMode.Rotate)
            return aliases[0];

        lock (_gate)
        {
            var next = _rotation.TryGetValue(rule.Name, out var i) ? i : 0;
            _rotation[rule.Name] = (next + 1) % aliases.Count;
            return aliases[next];
        }
    }

    private ApplyResult Record(
        WindowInfo info, Rule? rule, ApplyResult result, int attempts, string? detail)
    {
        log.Add(new ApplyEntry(
            DateTimeOffset.Now, info.Handle, info.Title, rule?.Name, result, attempts, detail));
        return result;
    }

    /// <summary>
    /// Olvida una ventana que Windows destruyó. Se llama desde el evento de
    /// destrucción, y arregla dos cosas que el conjunto de ventanas ya colocadas
    /// no podía resolver solo:
    ///
    ///  - crecía sin techo. MonSelect corre todo el día como tarea programada y
    ///    nunca sacaba un handle, así que el conjunto sólo se vaciaba al recargar
    ///    la config;
    ///  - Windows RECICLA los valores de hwnd. Uno reciclado que quedó adentro
    ///    hace que la ventana nueva se considere "ya colocada" y no se coloque
    ///    nunca — el mismo modo de fallar callado que el resto de este archivo
    ///    trata de eliminar.
    ///
    /// El estado de apply: first no se toca acá: ya lleva el instante de arranque
    /// del proceso en la clave, así que un pid reciclado no lo confunde y no
    /// depende de que nadie avise nada.
    /// </summary>
    public void Forget(nint handle)
    {
        lock (_gate)
            _placed.Remove(handle);
    }
}
