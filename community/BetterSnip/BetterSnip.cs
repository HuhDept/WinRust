// BetterSnip: press a key, crop, draw on it in red, press the key again, paste it anywhere.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("BetterSnip")]
[assembly: AssemblyProduct("BetterSnip")]
[assembly: AssemblyVersion("1.0.0.0")]

static class Program
{
    [STAThread]
    static void Main()
    {
        bool first, isNew;
        using (var mutex = new Mutex(true, "BetterSnip.Running", out first))
        using (var snip = new EventWaitHandle(false, EventResetMode.AutoReset, "BetterSnip.Snip", out isNew))
        {
            // Opening the exe while it is already running just takes a snip.
            if (!first) { snip.Set(); return; }
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            using (var app = new App(snip)) Application.Run(app);
        }
    }
}

class App : ApplicationContext
{
    const string RunKey = @"Software\Microsoft\Windows\CurrentVersion\Run";
    static readonly string KeyFile = Path.Combine(Application.StartupPath, "bettersnip-key.txt");

    readonly Control ui = new Control();   // used to get from the hook back onto the message loop
    readonly NotifyIcon tray = new NotifyIcon();
    readonly ToolStripMenuItem snipItem, keyItem, startupItem;
    readonly KeyboardHook hook;
    readonly RegisteredWaitHandle waiter;
    Keys key = Keys.PrintScreen;
    Overlay overlay;
    KeyPicker picker;
    System.Windows.Forms.Timer pasteTimer;

    public App(EventWaitHandle snip)
    {
        ui.CreateControl();
        IntPtr forceHandle = ui.Handle;
        LoadKey();

        snipItem = new ToolStripMenuItem("", null, delegate { Open(); });
        keyItem = new ToolStripMenuItem("Change key...", null, delegate { PickKey(); });
        startupItem = new ToolStripMenuItem("Start with Windows", null, delegate { ToggleStartup(); });
        var menu = new ContextMenuStrip();
        menu.Items.AddRange(new ToolStripItem[] { snipItem, keyItem, startupItem, new ToolStripSeparator(),
            new ToolStripMenuItem("Quit", null, delegate { ExitThread(); }) });
        menu.Opening += delegate { startupItem.Checked = StartsWithWindows(); };

        tray.Icon = Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        tray.ContextMenuStrip = menu;
        tray.MouseClick += (s, e) => { if (e.Button == MouseButtons.Left) Open(); };
        ShowKey();
        tray.Visible = true;

        hook = new KeyboardHook(OnKey);
        waiter = ThreadPool.RegisterWaitForSingleObject(snip, delegate { Later(Open); }, null, -1, false);
        string tip = "Press " + KeyName(key) + " to grab your screen.";
        if (TakePrintScreen()) tip += " Windows' own Print Screen shortcut for Snipping Tool is now off.";
        tray.ShowBalloonTip(3000, "BetterSnip is running", tip, ToolTipIcon.None);
    }

    void Later(Action a)
    {
        try { ui.BeginInvoke(a); } catch (InvalidOperationException) { }   // shutting down
    }

    // Runs inside the keyboard hook, so it only decides and queues. True means "swallow this key".
    bool OnKey(Keys k, bool ctrl, bool otherModifier)
    {
        if (picker != null)
        {
            if (KeyPicker.IsModifier(k)) return false;
            Later(() => { if (picker != null) picker.Offer(k); });
            return true;
        }
        if (k == key && !ctrl && !otherModifier)
        {
            Later(() => { if (overlay == null) Open(); else overlay.Finish(true); });
            return true;
        }
        if (overlay == null || otherModifier) return false;
        if (k == Keys.Escape && !ctrl) Later(() => { if (overlay != null) overlay.Finish(false); });
        else if ((k == Keys.Enter && !ctrl) || (k == Keys.C && ctrl)) Later(() => { if (overlay != null) overlay.Finish(true); });
        else if (k == Keys.Z && ctrl) Later(() => { if (overlay != null) overlay.Undo(); });
        else return false;
        return true;
    }

    void Open()
    {
        if (overlay != null || picker != null) return;
        try { overlay = new Overlay(Screen.FromPoint(Cursor.Position).Bounds); }
        catch (Exception e)   // e.g. the lock screen or a UAC prompt is up
        {
            tray.ShowBalloonTip(4000, "Couldn't grab the screen", e.Message, ToolTipIcon.Error);
            return;
        }
        overlay.FormClosed += delegate { overlay.Dispose(); overlay = null; };
        overlay.CopyFailed += delegate
        {
            tray.ShowBalloonTip(4000, "Couldn't copy", "Another app is using the clipboard. Try again.", ToolTipIcon.Error);
        };
        overlay.UploadClicked += OpenImgur;
        overlay.Show();
        overlay.Activate();
    }

    // Imgur no longer hands out API keys, so this uses its normal upload page: the snip is already
    // on the clipboard, so open the page and paste it in.
    void OpenImgur()
    {
        try { Process.Start("https://imgur.com/upload"); }
        catch (Exception e)
        {
            tray.ShowBalloonTip(4000, "Couldn't open Imgur", e.Message, ToolTipIcon.Error);
            return;
        }
        PasteIntoImgur();
    }

    // Presses Ctrl+V once an Imgur page has been in front for a moment. Gives up after 20 seconds.
    void PasteIntoImgur()
    {
        if (pasteTimer != null) pasteTimer.Dispose();
        var timer = pasteTimer = new System.Windows.Forms.Timer { Interval = 100 };
        string before = ForegroundTitle();
        bool changed = false;   // so an Imgur tab that was already open doesn't get the paste
        int ticks = 0, readyTicks = 0;
        timer.Tick += delegate
        {
            string title = ForegroundTitle();
            changed |= title != before;
            // Case matters: while loading, the title is the lowercase address.
            readyTicks = changed && title.Contains("Imgur") ? readyTicks + 1 : 0;
            bool ready = readyTicks >= 20 && Control.ModifierKeys == Keys.None;
            if (!ready && ++ticks < 200) return;
            timer.Dispose();
            if (pasteTimer == timer) pasteTimer = null;
            if (ready) SendKeys.SendWait("^v");
            else tray.ShowBalloonTip(5000, "Your snip is copied", "Press Ctrl+V on the Imgur page to upload it.", ToolTipIcon.None);
        };
        timer.Start();
    }

    static string ForegroundTitle()
    {
        var text = new StringBuilder(512);
        GetWindowText(GetForegroundWindow(), text, text.Capacity);
        return text.ToString();
    }

    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int max);

    void PickKey()
    {
        if (picker != null || overlay != null) return;
        using (picker = new KeyPicker())
        {
            if (picker.ShowDialog() == DialogResult.OK)
            {
                key = picker.Picked;
                try { File.WriteAllText(KeyFile, key.ToString()); }
                catch (Exception e) { MessageBox.Show("The new key works until you quit, but couldn't be saved:\n" + e.Message, "BetterSnip"); }
                ShowKey();
                TakePrintScreen();
            }
        }
        picker = null;
    }

    // Turns off "Use the Print screen key to open screen capture" in Windows, if that's the key we use.
    // A missing value counts as on, because that's the Windows 11 default. True means it was changed.
    bool TakePrintScreen()
    {
        if (key != Keys.PrintScreen) return false;
        const string name = "PrintScreenKeyForSnippingEnabled";
        try
        {
            using (var r = Registry.CurrentUser.CreateSubKey(@"Control Panel\Keyboard"))
            {
                if (0.Equals(r.GetValue(name))) return false;
                r.SetValue(name, 0, RegistryValueKind.DWord);
                return true;
            }
        }
        catch (UnauthorizedAccessException) { return false; }   // locked down; the keyboard hook still wins
        catch (System.Security.SecurityException) { return false; }
    }

    void LoadKey()
    {
        try
        {
            Keys k;
            if (File.Exists(KeyFile) && Enum.TryParse(File.ReadAllText(KeyFile).Trim(), out k) && KeyPicker.Allowed(k)) key = k;
        }
        catch (IOException) { }
        catch (UnauthorizedAccessException) { }
    }

    void ShowKey()
    {
        snipItem.Text = "Snip (" + KeyName(key) + ")";
        tray.Text = "BetterSnip: press " + KeyName(key);
    }

    public static string KeyName(Keys k) { return k == Keys.PrintScreen ? "Print Screen" : k.ToString(); }

    static string RunCommand { get { return "\"" + Application.ExecutablePath + "\""; } }

    static bool StartsWithWindows()
    {
        using (var r = Registry.CurrentUser.OpenSubKey(RunKey))
            return r != null && string.Equals(r.GetValue("BetterSnip") as string, RunCommand, StringComparison.OrdinalIgnoreCase);
    }

    static void ToggleStartup()
    {
        bool on = StartsWithWindows();
        using (var r = Registry.CurrentUser.CreateSubKey(RunKey))
        {
            if (on) r.DeleteValue("BetterSnip", false);
            else r.SetValue("BetterSnip", RunCommand);
        }
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            waiter.Unregister(null);
            if (pasteTimer != null) pasteTimer.Dispose();
            hook.Dispose();
            tray.Dispose();
            ui.Dispose();
        }
        base.Dispose(disposing);
    }
}

// The frozen screenshot covering one monitor. First you drag out a crop (or click for the whole
// screen), then you draw inside it with the marker and finish with the buttons.
class Overlay : Form
{
    static readonly Color Red = Color.FromArgb(255, 30, 30);
    static readonly Color Blue = Color.FromArgb(20, 120, 255);
    static readonly Color Green = Color.FromArgb(27, 183, 110);
    static readonly Color Gray = Color.FromArgb(70, 74, 84);

    readonly Bitmap shot, canvas, dimmed;
    readonly List<List<Point>> strokes = new List<List<Point>>();
    readonly float scale, penWidth;
    Rectangle undoButton, okButton, cancelButton, uploadButton;   // empty until the crop is chosen
    bool cropping = true;
    Point? cropStart;
    Rectangle crop;   // while cropping, the selection so far
    List<Point> current;
    Rectangle pressed, hovered;

    public event Action CopyFailed, UploadClicked;

    public Overlay(Rectangle screen)
    {
        shot = new Bitmap(screen.Width, screen.Height, PixelFormat.Format32bppRgb);
        using (var g = Graphics.FromImage(shot)) g.CopyFromScreen(screen.Location, Point.Empty, screen.Size);
        canvas = new Bitmap(shot.Width, shot.Height, PixelFormat.Format32bppRgb);
        Redraw();
        dimmed = new Bitmap(shot);
        using (var g = Graphics.FromImage(dimmed))
        using (var shade = new SolidBrush(Color.FromArgb(120, 0, 0, 0)))
            g.FillRectangle(shade, 0, 0, dimmed.Width, dimmed.Height);

        scale = Math.Max(1f, Math.Min(screen.Width, screen.Height) / 1080f);
        penWidth = 5 * scale;

        AutoScaleMode = AutoScaleMode.None;
        FormBorderStyle = FormBorderStyle.None;
        StartPosition = FormStartPosition.Manual;
        Bounds = screen;
        TopMost = true;
        ShowInTaskbar = false;
        Text = "BetterSnip";
        Cursor = Cursors.Cross;
        SetStyle(ControlStyles.AllPaintingInWmPaint | ControlStyles.UserPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.Opaque, true);
    }

    // False means the copy failed and the overlay is still open.
    public bool Finish(bool copy)
    {
        if (copy)
        {
            // Copying before choosing a crop takes the whole screen.
            var area = crop.IsEmpty ? new Rectangle(Point.Empty, shot.Size) : crop;
            try
            {
                using (var result = canvas.Clone(area, PixelFormat.Format32bppRgb))
                    Clipboard.SetDataObject(new DataObject(DataFormats.Bitmap, result), true, 10, 50);
            }
            catch (ExternalException)
            {
                if (CopyFailed != null) CopyFailed();
                return false;   // stay open so the drawing isn't lost
            }
        }
        Close();
        return true;
    }

    public void Undo()
    {
        if (current != null || cropping) return;
        if (strokes.Count == 0)   // nothing left to undo but the crop itself
        {
            cropping = true;
            crop = undoButton = okButton = cancelButton = uploadButton = hovered = pressed = Rectangle.Empty;
            Cursor = Cursors.Cross;
            Invalidate();
            return;
        }
        strokes.RemoveAt(strokes.Count - 1);
        Redraw();
        Invalidate();
    }

    void Redraw()
    {
        using (var g = Graphics.FromImage(canvas))
        {
            var all = new Rectangle(Point.Empty, shot.Size);
            g.DrawImage(shot, all, all, GraphicsUnit.Pixel);
        }
        foreach (var s in strokes)
            for (int i = 0; i < s.Count; i++) DrawSegment(s[Math.Max(0, i - 1)], s[i]);
    }

    void DrawSegment(Point a, Point b)
    {
        using (var g = Graphics.FromImage(canvas))
        using (var pen = new Pen(Red, penWidth))
        using (var brush = new SolidBrush(Red))
        {
            g.SetClip(crop);
            g.SmoothingMode = SmoothingMode.AntiAlias;
            if (a == b) { g.FillEllipse(brush, a.X - penWidth / 2, a.Y - penWidth / 2, penWidth, penWidth); return; }
            pen.StartCap = pen.EndCap = LineCap.Round;
            g.DrawLine(pen, a, b);
        }
    }

    void AddPoint(Point p)
    {
        Point from = current.Count == 0 ? p : current[current.Count - 1];
        if (current.Count > 0 && from == p) return;
        current.Add(p);
        DrawSegment(from, p);
        var dirty = Between(from, p);
        dirty.Inflate((int)penWidth + 2, (int)penWidth + 2);
        Invalidate(dirty);
    }

    void DragCrop(Point p)
    {
        var old = crop;
        crop = Between(cropStart.Value, p);
        crop.Intersect(new Rectangle(Point.Empty, shot.Size));
        Invalidate(Rectangle.Inflate(old.IsEmpty ? crop : Rectangle.Union(old, crop), 4, 4));
    }

    void EndCrop(Point p)
    {
        DragCrop(p);
        int click = (int)(6 * scale);   // a click can wobble a little
        if (crop.Width <= click && crop.Height <= click) crop = new Rectangle(Point.Empty, shot.Size);
        cropStart = null;
        cropping = false;
        PlaceButtons();
        Invalidate();
    }

    // Below the crop if there's room, else above it, else inside its bottom edge.
    void PlaceButtons()
    {
        int size = (int)(60 * scale), gap = (int)(18 * scale);
        int y = crop.Bottom + gap;
        if (y + size + gap > shot.Height) y = crop.Top - gap - size;
        if (y < gap) y = Math.Min(crop.Bottom, shot.Height - (int)(52 * scale)) - gap - size;
        int width = size * 4 + gap * 5;
        int x = Math.Max(gap, Math.Min(shot.Width - gap - width, crop.X + (crop.Width - width) / 2));
        undoButton = new Rectangle(x, y, size, size);
        okButton = new Rectangle(undoButton.Right + gap, y, size, size);
        cancelButton = new Rectangle(okButton.Right + gap, y, size, size);
        uploadButton = new Rectangle(cancelButton.Right + gap * 3, y, size, size);   // set apart: it puts the snip online
    }

    static Rectangle Between(Point a, Point b)
    {
        return Rectangle.FromLTRB(Math.Min(a.X, b.X), Math.Min(a.Y, b.Y), Math.Max(a.X, b.X) + 1, Math.Max(a.Y, b.Y) + 1);
    }

    Rectangle ButtonAt(Point p)
    {
        foreach (var button in new[] { undoButton, okButton, cancelButton, uploadButton })
            if (button.Contains(p)) return button;
        return Rectangle.Empty;
    }

    void InvalidateButtons() { Invalidate(Rectangle.Inflate(Rectangle.Union(undoButton, uploadButton), 12, 12)); }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left) return;
        if (cropping) { cropStart = e.Location; return; }
        pressed = ButtonAt(e.Location);
        if (!pressed.IsEmpty) return;
        current = new List<Point>();
        strokes.Add(current);
        AddPoint(e.Location);
        InvalidateButtons();   // hidden while drawing, so you can draw underneath them
    }

    protected override void OnMouseMove(MouseEventArgs e)
    {
        if (cropping) { if (cropStart != null) DragCrop(e.Location); return; }
        if (current != null) { AddPoint(e.Location); return; }
        var over = ButtonAt(e.Location);
        if (over == hovered) return;
        hovered = over;
        Cursor = over.IsEmpty ? Cursors.Cross : Cursors.Hand;
        InvalidateButtons();
    }

    protected override void OnMouseUp(MouseEventArgs e)
    {
        if (e.Button != MouseButtons.Left) return;
        if (cropping) { if (cropStart != null) EndCrop(e.Location); return; }
        if (current != null)
        {
            // A stroke that never touched the crop is invisible, so don't make undo step through it.
            bool visible = false;
            for (int i = 0; i < current.Count; i++)
                visible |= Rectangle.Inflate(Between(current[Math.Max(0, i - 1)], current[i]), (int)penWidth / 2, (int)penWidth / 2).IntersectsWith(crop);
            if (!visible) strokes.Remove(current);
            current = null;
            InvalidateButtons();
            return;
        }
        var target = pressed;
        pressed = Rectangle.Empty;
        if (target.IsEmpty || target != ButtonAt(e.Location)) return;
        if (target == uploadButton)
        {
            if (Finish(true) && UploadClicked != null) UploadClicked();
        }
        else if (target != undoButton) Finish(target == okButton);
        else if (strokes.Count > 0) Undo();   // unlike Ctrl+Z, extra clicks never throw away the crop
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        e.Graphics.DrawImage(dimmed, e.ClipRectangle, e.ClipRectangle, GraphicsUnit.Pixel);
        var bright = Rectangle.Intersect(crop, e.ClipRectangle);
        if (!bright.IsEmpty) e.Graphics.DrawImage(canvas, bright, bright, GraphicsUnit.Pixel);
        if (!crop.IsEmpty) e.Graphics.DrawRectangle(Pens.White, crop.X - 1, crop.Y - 1, crop.Width + 1, crop.Height + 1);
        if (cropping || current != null) return;
        e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
        DrawUndoButton(e.Graphics);
        DrawButton(e.Graphics, uploadButton, Green, new[] { new PointF(.50f, .74f), new PointF(.50f, .28f) },
                                                    new[] { new PointF(.30f, .47f), new PointF(.50f, .27f), new PointF(.70f, .47f) });
        DrawButton(e.Graphics, okButton, Blue, new[] { new PointF(.27f, .53f), new PointF(.43f, .69f), new PointF(.74f, .34f) });
        DrawButton(e.Graphics, cancelButton, Red, new[] { new PointF(.32f, .32f), new PointF(.68f, .68f) },
                                                  new[] { new PointF(.68f, .32f), new PointF(.32f, .68f) });
    }

    // Faded when there is nothing to undo.
    void DrawUndoButton(Graphics g)
    {
        bool enabled = strokes.Count > 0;
        var r = undoButton;
        if (enabled && r == hovered) r.Inflate(r.Width / 16, r.Width / 16);
        var white = Color.FromArgb(enabled ? 255 : 90, Color.White);
        using (var fill = new SolidBrush(Color.FromArgb(enabled ? 255 : 130, Gray)))
        using (var ring = new Pen(white, r.Width / 20f))
        using (var mark = new Pen(white, r.Width / 11f))
        using (var arrow = new GraphicsPath())
        {
            mark.StartCap = mark.EndCap = LineCap.Round;
            mark.LineJoin = LineJoin.Round;
            g.FillEllipse(fill, r);
            g.DrawEllipse(ring, r);
            // One path, so the faded version has no darker spots where lines overlap.
            Func<float, float, PointF> at = (x, y) => new PointF(r.X + x * r.Width, r.Y + y * r.Height);
            arrow.AddLines(new[] { at(.40f, .26f), at(.27f, .40f), at(.40f, .54f) });
            arrow.StartFigure();
            arrow.AddLine(at(.27f, .40f), at(.56f, .40f));
            arrow.AddArc(r.X + .41f * r.Width, r.Y + .40f * r.Height, .30f * r.Width, .30f * r.Height, 270, 180);
            arrow.AddLine(at(.56f, .70f), at(.42f, .70f));
            g.DrawPath(mark, arrow);
        }
    }

    void DrawButton(Graphics g, Rectangle r, Color color, params PointF[][] lines)
    {
        if (r == hovered) r.Inflate(r.Width / 16, r.Width / 16);
        using (var fill = new SolidBrush(color))
        using (var ring = new Pen(Color.White, r.Width / 20f))
        using (var mark = new Pen(Color.White, r.Width / 9f))
        {
            mark.StartCap = mark.EndCap = LineCap.Round;
            mark.LineJoin = LineJoin.Round;
            g.FillEllipse(fill, r);
            g.DrawEllipse(ring, r);
            foreach (var line in lines)
                g.DrawLines(mark, Array.ConvertAll(line, p => new PointF(r.X + p.X * r.Width, r.Y + p.Y * r.Height)));
        }
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing) { shot.Dispose(); canvas.Dispose(); dimmed.Dispose(); }
        base.Dispose(disposing);
    }
}

class KeyPicker : Form
{
    public Keys Picked;
    readonly Label label = new Label();

    public KeyPicker()
    {
        Text = "BetterSnip";
        Font = new Font("Segoe UI", 11);
        ClientSize = new Size(440, 130);
        FormBorderStyle = FormBorderStyle.FixedDialog;
        MaximizeBox = MinimizeBox = false;
        StartPosition = FormStartPosition.CenterScreen;
        TopMost = true;
        label.Dock = DockStyle.Fill;
        label.TextAlign = ContentAlignment.MiddleCenter;
        label.Text = "Press the key you want to snip with.\n(Esc to cancel)";
        Controls.Add(label);
    }

    public void Offer(Keys k)
    {
        if (k == Keys.Escape) { DialogResult = DialogResult.Cancel; return; }
        if (!Allowed(k)) { label.Text = "You need " + k + " for normal typing.\nTry an F key, Print Screen, Pause or Insert."; return; }
        Picked = k;
        DialogResult = DialogResult.OK;
    }

    public static bool IsModifier(Keys k)
    {
        return (k >= Keys.LShiftKey && k <= Keys.RMenu) || (k >= Keys.ShiftKey && k <= Keys.Menu) || k == Keys.LWin || k == Keys.RWin;
    }

    // The key stops doing its usual job everywhere, so only offer ones people can spare.
    public static bool Allowed(Keys k)
    {
        return (k >= Keys.F1 && k <= Keys.F24) || (k >= Keys.NumPad0 && k <= Keys.Divide)
            || k == Keys.PrintScreen || k == Keys.Pause || k == Keys.Scroll || k == Keys.Insert || k == Keys.Home || k == Keys.End
            || k == Keys.PageUp || k == Keys.PageDown || k == Keys.Apps
            || (k >= Keys.BrowserBack && k <= Keys.LaunchApplication2);
    }
}

// A low-level hook rather than RegisterHotKey: Windows 11 gives Print Screen to its own Snipping Tool,
// and the hook gets there first even before the setting change in TakePrintScreen has kicked in.
class KeyboardHook : IDisposable
{
    public delegate bool Handler(Keys key, bool ctrl, bool otherModifier);
    delegate IntPtr HookProc(int code, IntPtr msg, IntPtr data);

    readonly Handler handler;
    readonly HookProc proc;   // kept in a field so it isn't garbage collected
    readonly IntPtr hook;
    readonly HashSet<int> swallowed = new HashSet<int>();

    public KeyboardHook(Handler handler)
    {
        this.handler = handler;
        proc = OnHook;
        hook = SetWindowsHookEx(13, proc, GetModuleHandle(null), 0);   // WH_KEYBOARD_LL
        if (hook == IntPtr.Zero) throw new System.ComponentModel.Win32Exception();
    }

    IntPtr OnHook(int code, IntPtr msg, IntPtr data)
    {
        if (code >= 0)
        {
            int vk = Marshal.ReadInt32(data);
            bool up = (int)msg == 0x101 || (int)msg == 0x105;   // WM_KEYUP, WM_SYSKEYUP
            if (up) { if (swallowed.Remove(vk)) return (IntPtr)1; }
            else if (swallowed.Contains(vk)) return (IntPtr)1;  // held down: ignore auto-repeat
            else if (handler((Keys)vk, Down(Keys.ControlKey), Down(Keys.ShiftKey) || Down(Keys.Menu) || Down(Keys.LWin) || Down(Keys.RWin)))
            {
                swallowed.Add(vk);
                return (IntPtr)1;
            }
        }
        return CallNextHookEx(hook, code, msg, data);
    }

    static bool Down(Keys k) { return GetAsyncKeyState((int)k) < 0; }

    public void Dispose() { UnhookWindowsHookEx(hook); }

    [DllImport("user32.dll", SetLastError = true)] static extern IntPtr SetWindowsHookEx(int id, HookProc proc, IntPtr module, uint thread);
    [DllImport("user32.dll")] static extern bool UnhookWindowsHookEx(IntPtr hook);
    [DllImport("user32.dll")] static extern IntPtr CallNextHookEx(IntPtr hook, int code, IntPtr msg, IntPtr data);
    [DllImport("user32.dll")] static extern short GetAsyncKeyState(int vk);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetModuleHandle(string name);
}
