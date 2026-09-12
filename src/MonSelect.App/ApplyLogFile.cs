using System.IO;
using MonSelect.Core.Engine;

namespace MonSelect.App;

/// <summary>
/// Vuelca las aplicaciones a un archivo por día y borra los viejos. El log en
/// memoria de ApplyLog alimenta la GUI de F2; éste es el que sobrevive a un
/// reinicio y sirve para entender por qué una app no obedeció ayer.
/// </summary>
public sealed class ApplyLogFile(int keepDays = 7)
{
    private readonly Lock _gate = new();

    public void Write(ApplyEntry entry)
    {
        // El hwnd se escribe porque sin él dos líneas consecutivas de la misma
        // regla son indistinguibles, y la pregunta que hay que poder contestar
        // leyendo esto es justamente "¿le pegó a la ventana principal o a otra?".
        // Investigando por qué una regla se aplicaba sesenta veces por día no se
        // pudo decidir eso con el log en la mano: había que salir a enumerar
        // ventanas a mano contra el escritorio vivo.
        var line = string.Join('\t',
            entry.At.ToString("O"),
            entry.Result,
            entry.RuleName ?? "-",
            entry.Attempts,
            Hex(entry.Handle),
            OneLine(entry.Title),
            OneLine(entry.Detail ?? "-"));

        lock (_gate)
        {
            Directory.CreateDirectory(ConfigPaths.LogDirectory);
            File.AppendAllText(PathForToday(), line + Environment.NewLine);
        }
    }

    /// <summary>
    /// Anota algo que no es la colocación de una ventana concreta: por ahora,
    /// que se curó un monitorDevicePath viejo. Va al mismo archivo porque es la
    /// única traza que sobrevive al reinicio, y sin ella un cambio de driver
    /// reescribe rules.yaml sin dejar rastro de por qué.
    /// </summary>
    public void WriteNote(string text)
    {
        // Misma cantidad de columnas que una entrada normal: cualquier cosa que
        // parsee el log por tabs sigue funcionando, con "Note" en la columna del
        // resultado, que ApplyResult nunca usa.
        var line = string.Join('\t',
            DateTimeOffset.Now.ToString("O"), "Note", "-", 0, "-", string.Empty, OneLine(text));

        lock (_gate)
        {
            Directory.CreateDirectory(ConfigPaths.LogDirectory);
            File.AppendAllText(PathForToday(), line + Environment.NewLine);
        }
    }

    /// <summary>Igual que lo muestran Spy++ y el volcado de --diagnose, para poder cotejar.</summary>
    private static string Hex(nint handle) => $"0x{handle.ToInt64():X}";

    /// <summary>
    /// Deja el campo en una sola línea y sin tabs. El título lo elige la
    /// aplicación ajena, no nosotros, y algunas lo escriben con saltos de línea
    /// adentro — los instaladores de InnoSetup ponen el párrafo entero del
    /// diálogo como título. Escrito crudo, ese título parte una entrada en
    /// varias líneas y corre las columnas de todo lo que sigue: el log deja de
    /// poder leerse por tabs justo cuando hace falta. Un tab hace lo mismo en
    /// silencio, sin siquiera partir la línea.
    /// </summary>
    private static string OneLine(string text)
        => text.Replace('\t', ' ').Replace('\r', ' ').Replace('\n', ' ');

    private static string PathForToday()
        => Path.Combine(ConfigPaths.LogDirectory, $"monselect-{DateTime.Now:yyyy-MM-dd}.log");

    public void Prune()
    {
        if (!Directory.Exists(ConfigPaths.LogDirectory))
            return;

        var cutoff = DateTime.Now.AddDays(-keepDays);

        foreach (var file in Directory.EnumerateFiles(ConfigPaths.LogDirectory, "monselect-*.log"))
        {
            try
            {
                if (File.GetLastWriteTime(file) < cutoff)
                    File.Delete(file);
            }
            catch (IOException)
            {
                // Un archivo en uso se borra la próxima vez. No vale abortar por esto.
            }
        }
    }
}
