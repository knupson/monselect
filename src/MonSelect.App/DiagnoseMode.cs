using MonSelect.Core.Engine;
using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

namespace MonSelect.App;

/// <summary>
/// Vuelca cada ventana que aparece con todos sus campos de matcheo. Es la
/// herramienta con la que se escriben reglas para aplicaciones difíciles.
/// </summary>
public static class DiagnoseMode
{
    public static int Run()
    {
        using var watcher = new WindowWatcher();
        var system = new Win32WindowSystem();
        var probe = new WindowProbe(system);

        watcher.WindowAppeared += hwnd =>
        {
            var info = probe.Describe(hwnd);
            if (info is null)
                return;

            // Las ventanas sin título se muestran. Esconderlas era lo que hacía
            // esta herramienta inútil justo para el caso difícil: el motor SÍ
            // las evaluaba, así que cuando una regla le pegaba a una auxiliar en
            // vez de a la ventana principal, --diagnose no mostraba nada y el
            // log tampoco. Se marcan, no se ocultan.
            Console.WriteLine(new string('-', 70));
            Console.WriteLine($"hwnd    : 0x{hwnd.ToInt64():X}");
            Console.WriteLine($"title   : {(info.Title.Length == 0 ? "<sin titulo>" : info.Title)}");
            Console.WriteLine($"exe     : {info.ExePath ?? "<sin acceso>"}");
            Console.WriteLine($"cmdline : {info.CommandLine ?? "<sin acceso>"}");
            Console.WriteLine($"class   : {info.ClassName}");
            Console.WriteLine($"state   : {info.CurrentState}");
            Console.WriteLine($"bounds  : {info.Bounds}");

            // La razón por la que el motor la va a ignorar o no, dicha en el
            // lugar donde el usuario está tratando de entender por qué su regla
            // no hace nada. Los tres insumos se imprimen crudos: cuando una
            // regla le pega a la ventana equivocada, esto es lo que hay que
            // poder leer sin salir a enumerar ventanas a mano.
            var owner = system.HasOwner(hwnd);
            var exStyle = system.GetExStyle(hwnd);

            Console.WriteLine(
                $"visible : {(info.IsVisible ? "si" : "NO")}   dueno: {(owner ? "SI" : "no")}   " +
                $"exstyle: 0x{exStyle:X8}{ExStyleNotes(exStyle)}");

            Console.WriteLine(info.IsApplicationWindow
                ? "motor   : la evalua contra las reglas"
                : "motor   : LA DESCARTA — es auxiliar, no una ventana de aplicacion");
        };

        watcher.Start();
        Console.WriteLine("MonSelect --diagnose. Abrí aplicaciones. Enter para salir.");
        Console.ReadLine();
        return 0;
    }

    private static string ExStyleNotes(uint exStyle)
    {
        var notes = new List<string>();

        if ((exStyle & (uint)WindowExStyles.ToolWindow) != 0)
            notes.Add("TOOLWINDOW");

        if ((exStyle & (uint)WindowExStyles.AppWindow) != 0)
            notes.Add("APPWINDOW");

        return notes.Count == 0 ? string.Empty : $" ({string.Join('|', notes)})";
    }
}
