using System.IO;
using System.Runtime.InteropServices;

namespace MonSelect.App;

/// <summary>
/// Engancha la salida estándar a la consola desde la que se invocó la app.
///
/// <c>MonSelect.App</c> es <c>WinExe</c> — tiene que serlo, porque es una app de
/// bandeja y un <c>OutputType</c> de consola le abriría una ventana negra a cada
/// arranque. El efecto colateral es que Windows NO le adjunta la consola del
/// padre: todo <c>Console.WriteLine</c> se escribe en un handle inválido y se
/// pierde. Los modos de línea de comandos quedaban mudos — <c>--diagnose</c>,
/// que existe para escribir reglas contra aplicaciones difíciles, no imprimía
/// una sola línea, y <c>--apply-now</c> no decía cuántas ventanas tocó.
///
/// Se descubrió teniendo que escribir una herramienta aparte en tools/probe
/// para ver lo que --diagnose ya sabía y no podía mostrar.
///
/// Cuando la salida ya viene redirigida a un archivo o a una tubería, no se
/// toca nada: ese handle sí es válido y adjuntarse a la consola del padre lo
/// pisaría.
/// </summary>
internal static class ConsoleAttach
{
    private const uint AttachParentProcess = 0xFFFFFFFF;

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool AttachConsole(uint processId);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern nint GetStdHandle(int handle);

    private const int StdOutputHandle = -11;

    public static void ToParentIfNeeded()
    {
        // Un handle de salida válido significa que alguien ya redirigió stdout
        // (`MonSelect.App.exe --diagnose > log.txt`, o una tubería). Respetarlo.
        // Windows devuelve NULL cuando el proceso no tiene salida estándar —el
        // caso de un WinExe lanzado desde una consola— e INVALID_HANDLE_VALUE
        // (-1) ante un error; los dos significan "no hay dónde escribir".
        var current = GetStdHandle(StdOutputHandle);
        if (current != 0 && current != -1)
            return;

        if (!AttachConsole(AttachParentProcess))
            return;

        // Los writers de Console se resuelven una sola vez, la primera vez que
        // se los usa. Si algo ya escribió antes de adjuntarse, quedaron
        // apuntando a la nada; rehacerlos es lo que hace que la salida aparezca.
        var stdout = new StreamWriter(Console.OpenStandardOutput()) { AutoFlush = true };
        Console.SetOut(stdout);

        var stderr = new StreamWriter(Console.OpenStandardError()) { AutoFlush = true };
        Console.SetError(stderr);
    }
}
