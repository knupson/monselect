using System.Text.Json;

namespace MonSelect.Core.Windows;

// Reemplazo exclusivo del probe: conserva la semántica en memoria y la lectura
// del historial de la app. Save no tiene ningún camino hacia el filesystem.
public sealed record BorderlessRecord(long Handle, uint ProcessId, long ProcessStartTicks, uint OriginalStyle);

public sealed class StyleStore(string path)
{
    private readonly Dictionary<long, BorderlessRecord> _records = new();
    public void Remember(BorderlessRecord record) => _records.TryAdd(record.Handle, record);
    public bool TryGet(long handle, out BorderlessRecord record) => _records.TryGetValue(handle, out record!);
    public BorderlessRecord? Forget(long handle) => _records.Remove(handle, out var record) ? record : null;
    public IReadOnlyCollection<BorderlessRecord> All() => _records.Values;
    public void Save() { }
    public void Load()
    {
        _records.Clear();
        if (!File.Exists(path)) return;
        try
        {
            foreach (var record in JsonSerializer.Deserialize<List<BorderlessRecord>>(File.ReadAllText(path)) ?? [])
                _records[record.Handle] = record;
        }
        catch (JsonException) { _records.Clear(); }
    }
}
