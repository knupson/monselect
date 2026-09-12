using MonSelect.Core.Win32;

namespace MonSelect.Core.Windows;

/// <summary>
/// Aplica un <see cref="TargetPlacement"/> a una ventana concreta. No decide
/// nada: el qué lo calculó <see cref="PlacementCalculator"/>, acá sólo está el cómo.
/// </summary>
public sealed class WindowPlacer(IWindowSystem system, StyleStore styles)
{
    /// <param name="bleed">
    /// Píxeles que la propia app se come de su rect visible dibujando su
    /// propio borde (F2). Se expande el rect pedido por este tanto en las
    /// cuatro puntas antes de la conversión a rect externo — son dos
    /// correcciones distintas que se componen, no una sola: ésta arregla lo
    /// que la app le hace a su contenido; <see cref="ToOuterRect"/> arregla lo
    /// que DWM le agrega a la ventana entera.
    /// </param>
    public void Apply(
        nint handle, uint processId, long processStartTicks, TargetPlacement target, int bleed = 0)
    {
        if (!system.IsWindow(handle))
            return;

        // Invariante, independiente de las reglas: MonSelect mueve ventanas, no
        // las muestra. SetWindowPlacement fija showCmd, y un showCmd de
        // Normal/Maximized/Minimized contra una ventana oculta la hace
        // aparecer en pantalla. Ninguna regla puede pedir eso: el usuario
        // escribió "poné esta ventana en tal monitor", nunca "creá en pantalla
        // una ventana que su app decidió no mostrar".
        //
        // Es el peor modo de fallar que tuvo este programa. Un
        // Frame("PopupMessageWindow") que Java realiza con addNotify() para
        // montar el icono de bandeja nunca se muestra; con state: maximized,
        // MonSelect lo mostraba en blanco y a pantalla completa.
        //
        // Va acá y no sólo en RuleEngine a propósito: éste es el único punto
        // por el que pasa toda mutación, así que la garantía no depende de que
        // cada camino nuevo se acuerde de filtrar.
        if (!system.IsVisible(handle))
            return;

        if (target.StripBorders)
            StripFrame(handle, processId, processStartTicks);

        // SetWindowPlacement fija showCmd y rcNormalPosition juntos. Hacerlo en
        // dos pasos haría que la ventana aparezca en el monitor viejo y salte.
        // Una ventana colocada en un rect exacto se quiere pegada a algo: al
        // borde del monitor o a otra ventana. El redondeo de Win11 deja ver el
        // escritorio justo en esas juntas.
        if (target.ShowCmd == ShowCommand.Normal)
            system.SetSquareCorners(handle);

        var wanted = ToOuterRect(handle, ExpandForBleed(target.NormalPosition, bleed));

        // Una ventana que YA está maximizada ignora el rcNormalPosition nuevo:
        // Windows se queda con el estado maximizado que tiene y la ventana no
        // se mueve del monitor donde está. Medido el 2026-09-10 con Claude
        // Desktop maximizada en DISPLAY1 y una regla que la quería en DISPLAY3:
        // un solo SetWindowPlacement la dejó en (-8,-8)-(1928,1056), idéntica;
        // restaurarla primero y volver a maximizarla la puso en DISPLAY3. El
        // log reportaba "Resisted" tras agotar los cuatro reintentos y le
        // echaba la culpa a la aplicación, cuando la llamada no podía andar.
        //
        // La restauración va al rect del DESTINO, así que el fotograma
        // intermedio ya está en el monitor de destino: la ventana no salta
        // desde el viejo, que es lo que este código evitaba en primer lugar.
        if (NeedsRestoreFirst(handle, target))
            system.SetPlacement(handle, ShowCommand.Normal, wanted);

        system.SetPlacement(handle, target.ShowCmd, wanted);
    }

    /// <summary>
    /// True si hay que restaurar antes de maximizar: la ventana está maximizada
    /// y el destino la quiere en otro monitor. Si ya está maximizada donde
    /// corresponde no se toca — el paso extra costaría un parpadeo visible cada
    /// vez que se reaplican las reglas, que es a cada recarga de la config.
    /// </summary>
    private bool NeedsRestoreFirst(nint handle, TargetPlacement target)
    {
        if (target.ShowCmd != ShowCommand.Maximized)
            return false;

        if (!StyleMath.IsMaximized(system.GetStyle(handle)))
            return false;

        return !Contains(target.ExpectedBounds, Centre(system.GetBounds(handle)));
    }

    private static (int X, int Y) Centre(Rect rect)
        => (rect.Left + rect.Width / 2, rect.Top + rect.Height / 2);

    private static bool Contains(Rect rect, (int X, int Y) point)
        => point.X >= rect.Left && point.X < rect.Right
           && point.Y >= rect.Top && point.Y < rect.Bottom;

    /// <summary>
    /// Expande el rect pedido por <paramref name="bleed"/> píxeles a cada
    /// lado: si la app se come 1px de borde propio en las cuatro puntas, hay
    /// que pedirle a Windows 1px más de lo escrito en la regla para que el
    /// contenido termine exactamente donde la regla dice.
    /// </summary>
    internal static Rect ExpandForBleed(Rect rect, int bleed)
        => bleed == 0
            ? rect
            : Rect.FromLtrb(
                rect.Left - bleed, rect.Top - bleed, rect.Right + bleed, rect.Bottom + bleed);

    /// <summary>Devuelve false si la ventana nunca fue convertida a borderless.</summary>
    public bool Revert(nint handle)
    {
        if (!system.IsWindow(handle))
            return false;

        var record = styles.Forget(handle);
        if (record is null)
            return false;

        system.SetStyle(handle, record.OriginalStyle);
        system.ApplyFrameChange(handle);
        return true;
    }

    /// <summary>
    /// Revierte todas las ventanas borderless que <see cref="StyleStore"/> tiene
    /// registradas. Pensado para el ítem de menú de bandeja: sin esto, un
    /// borderless nunca tiene vuelta atrás desde la app (spec §9). Debe correr
    /// en el hilo dueño de la mutación de ventanas — ver <c>WindowWatcher.Post</c>.
    /// </summary>
    /// <returns>Cuántas ventanas se restauraron de verdad.</returns>
    public int RevertAll()
    {
        var restored = 0;
        var changed = false;

        // Instantánea: Revert() y el descarte de abajo mutan styles por dentro
        // (styles.Forget), y styles.All() expone la colección viva.
        foreach (var record in styles.All().ToList())
        {
            var handle = (nint)record.Handle;

            if (Revert(handle))
            {
                restored++;
                changed = true;
                continue;
            }

            // La ventana ya no existe: el registro es basura acumulada, se
            // descarta en silencio en vez de quedar para siempre en el store.
            if (!system.IsWindow(handle) && styles.Forget(record.Handle) is not null)
                changed = true;
        }

        if (changed)
            styles.Save();

        return restored;
    }

    /// <summary>
    /// Un rect escrito por una persona describe lo que se ve. Windows posiciona
    /// por el rect externo, que incluye el marco invisible de DWM (7px a los
    /// lados y abajo en Win11). Sin esta conversión, una ventana pegada al borde
    /// del monitor deja una franja de escritorio visible — que es exactamente lo
    /// que el snap de Windows no hace.
    /// </summary>
    private Rect ToOuterRect(nint handle, Rect wanted)
    {
        var outer = system.GetBounds(handle);
        var visible = system.GetVisibleBounds(handle);

        if (outer.IsEmpty || visible.IsEmpty)
            return wanted;

        return Rect.FromLtrb(
            wanted.Left - (visible.Left - outer.Left),
            wanted.Top - (visible.Top - outer.Top),
            wanted.Right + (outer.Right - visible.Right),
            wanted.Bottom + (outer.Bottom - visible.Bottom));
    }

    private void StripFrame(nint handle, uint processId, long processStartTicks)
    {
        var current = system.GetStyle(handle);

        // Sólo se guarda si todavía tiene marco. Si ya es borderless, el style
        // actual no es el original y guardarlo perdería la posibilidad de revertir.
        if (!StyleMath.IsBorderless(current))
        {
            styles.Remember(new BorderlessRecord(handle, processId, processStartTicks, current));
            styles.Save();
        }

        system.SetStyle(handle, StyleMath.StripBorders(current));

        // Sin SWP_FRAMECHANGED el cambio de style no se refleja: la ventana
        // conserva el área no cliente hasta el próximo recálculo.
        system.ApplyFrameChange(handle);
    }
}
