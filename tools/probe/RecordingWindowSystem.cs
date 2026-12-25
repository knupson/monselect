using MonSelect.Core.Win32;
using MonSelect.Core.Windows;

public sealed record RecordedCall(nint Handle, string Op, string Args);

public sealed class RecordingWindowSystem(IWindowSystem inner) : IWindowSystem
{
    public List<RecordedCall> Calls { get; } = [];
    private void Record(nint h, string op, string args = "{}") => Calls.Add(new(h, op, args));
    public bool IsWindow(nint h) => inner.IsWindow(h);
    public bool IsVisible(nint h) => inner.IsVisible(h);
    public Rect GetBounds(nint h) => inner.GetBounds(h);
    public Rect GetVisibleBounds(nint h) => inner.GetVisibleBounds(h);
    public uint GetStyle(nint h) => inner.GetStyle(h);
    public uint GetExStyle(nint h) => inner.GetExStyle(h);
    public bool HasOwner(nint h) => inner.HasOwner(h);
    public int MeasureContentInset(nint h) => inner.MeasureContentInset(h);
    public void SetSquareCorners(nint h) => Record(h, "set_square_corners");
    public void SetStyle(nint h, uint style) => Record(h, "set_style", $"{{\"style\":{style}}}");
    public void ApplyFrameChange(nint h) => Record(h, "apply_frame_change");
    public void Show(nint h, ShowCommand cmd) => Record(h, "show", $"{{\"show_cmd\":{(int)cmd}}}");
    public void SetPlacement(nint h, ShowCommand cmd, Rect rect) => Record(h, "set_placement",
        $"{{\"show_cmd\":{(int)cmd},\"left\":{rect.Left},\"top\":{rect.Top},\"right\":{rect.Right},\"bottom\":{rect.Bottom}}}");
}
