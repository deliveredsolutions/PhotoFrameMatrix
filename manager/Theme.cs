// The look of the app: colours, and the few controls that Windows does not draw this way by itself.
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace PhotoFrameManager
{
    static class Theme
    {
        public static readonly Color Back = Color.FromArgb(22, 28, 46), Side = Color.FromArgb(27, 34, 56), Card = Color.FromArgb(32, 40, 66), Raised = Color.FromArgb(43, 53, 86),
            Line = Color.FromArgb(56, 67, 104), Text = Color.FromArgb(242, 245, 255), Faint = Color.FromArgb(154, 166, 203), Accent = Color.FromArgb(61, 99, 245), AccentHot = Color.FromArgb(88, 122, 255),
            Good = Color.FromArgb(61, 207, 142), Warn = Color.FromArgb(247, 197, 72), Bad = Color.FromArgb(242, 92, 98);

        public static readonly Font Big = new Font("Segoe UI Semibold", 20f), Title = new Font("Segoe UI Semibold", 13f), Bold = new Font("Segoe UI Semibold", 9.75f), Small = new Font("Segoe UI", 8.5f);

        public static Color Light(Health h) { return h == Health.Healthy ? Good : h == Health.Unhealthy ? Warn : h == Health.Unreachable ? Bad : Line; }

        public static GraphicsPath Round(RectangleF r, float d)
        {
            var p = new GraphicsPath();
            d = Math.Min(d, Math.Min(r.Width, r.Height));
            if (d < 1) { p.AddRectangle(r); return p; }
            p.AddArc(r.X, r.Y, d, d, 180, 90); p.AddArc(r.Right - d, r.Y, d, d, 270, 90);
            p.AddArc(r.Right - d, r.Bottom - d, d, d, 0, 90); p.AddArc(r.X, r.Bottom - d, d, d, 90, 90);
            p.CloseFigure();
            return p;
        }

        public static void Fill(Graphics g, RectangleF r, float d, Color c)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (var p = Round(r, d)) using (var b = new SolidBrush(c)) g.FillPath(b, p);
        }

        /// A small picture frame, lying or standing. Returns the width it takes, 0 if the orientation is not known.
        public static int Shape(Graphics g, int x, int middle, string orientation, Color c)
        {
            if (orientation != "landscape" && orientation != "portrait") return 0;
            int w = Ui.Px(15), h = Ui.Px(10); if (orientation == "portrait") { int t = w; w = h; h = t; }
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (var p = Round(new RectangleF(x + 0.5f, middle - h / 2f, w, h), Ui.Px(4))) using (var pen = new Pen(c, Ui.Px(3) / 2f)) g.DrawPath(pen, p);
            return w + Ui.Px(2);
        }
        public static int Width(string t, Font f) { return TextRenderer.MeasureText(t, f, Size.Empty, TextFormatFlags.NoPadding | TextFormatFlags.NoPrefix | TextFormatFlags.SingleLine).Width; }

        public static void Dot(Graphics g, float x, float y, float d, Color c)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            using (var b = new SolidBrush(c)) g.FillEllipse(b, x, y, d, d);
        }

        public static void Write(Graphics g, string t, Font f, Color c, Rectangle r, TextFormatFlags more = 0)
        {
            TextRenderer.DrawText(g, t, f, r, c, TextFormatFlags.NoPrefix | TextFormatFlags.EndEllipsis | more);
        }

        /// For places where Windows would cut a centred text off at both ends.
        public static string Fit(string t, Font f, int width)
        {
            if (TextRenderer.MeasureText(t, f, Size.Empty, TextFormatFlags.NoPadding | TextFormatFlags.NoPrefix).Width <= width) return t;
            while (t.Length > 1 && TextRenderer.MeasureText(t.TrimEnd() + "\u2026", f, Size.Empty, TextFormatFlags.NoPadding | TextFormatFlags.NoPrefix).Width > width) t = t.Substring(0, t.Length - 1);
            return t.TrimEnd() + "\u2026";
        }

        [DllImport("uxtheme.dll", CharSet = CharSet.Unicode)] static extern int SetWindowTheme(IntPtr w, string app, string ids);
        [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr w, int what, ref int value, int size);
        static readonly bool Windows = Environment.OSVersion.Platform == PlatformID.Win32NT;

        /// Dark scroll bars, where Windows has them.
        public static void Scrollbars(Control c)
        {
            if (!Windows) return;
            EventHandler set = (s, e) => SetWindowTheme(c.Handle, "DarkMode_Explorer", null);
            c.HandleCreated += set;
            if (c.IsHandleCreated) set(null, null);
        }

        /// Dark title bar: Windows 10 from 2020 on. Windows 11 also takes the exact colour. Older ones ignore it.
        public static void TitleBar(Form f)
        {
            f.BackColor = Back; f.ForeColor = Text;
            if (!Windows) return;
            f.HandleCreated += (s, e) =>
            {
                int yes = 1, colour = ColorTranslator.ToWin32(Back);
                DwmSetWindowAttribute(f.Handle, 20, ref yes, 4); DwmSetWindowAttribute(f.Handle, 35, ref colour, 4);
            };
        }

        /// Small line drawings, so no icon font is needed. Drawn into a square of 20 units.
        public static void Icon(Graphics g, string what, float x, float y, float size, Color c)
        {
            var old = g.Transform; g.SmoothingMode = SmoothingMode.AntiAlias;
            g.TranslateTransform(x, y); g.ScaleTransform(size / 20f, size / 20f);
            using (var p = new Pen(c, 1.7f) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                switch (what)
                {
                    case "frames": using (var r = Round(new RectangleF(2, 3, 16, 13), 4)) g.DrawPath(p, r); g.DrawLines(p, new[] { new PointF(4, 14), new PointF(8, 9), new PointF(11, 12), new PointF(13, 10), new PointF(16, 14) }); g.DrawEllipse(p, 12, 5.6f, 1.8f, 1.8f); break;
                    case "card": g.DrawPolygon(p, new[] { new PointF(4, 2), new PointF(12, 2), new PointF(16, 6), new PointF(16, 18), new PointF(4, 18) }); foreach (var i in new[] { 7f, 9.6f, 12.2f }) g.DrawLine(p, i, 5, i, 8); break;
                    case "key": g.DrawEllipse(p, 2, 8, 8, 8); g.DrawLine(p, 9, 9.5f, 17, 2.5f); g.DrawLine(p, 14, 5.2f, 16.5f, 8); break;
                    case "update": g.DrawLine(p, 10, 2, 10, 12); g.DrawLines(p, new[] { new PointF(6, 8.5f), new PointF(10, 12.5f), new PointF(14, 8.5f) }); g.DrawLines(p, new[] { new PointF(3, 13), new PointF(3, 17), new PointF(17, 17), new PointF(17, 13) }); break;
                }
            g.Transform = old;
        }
    }

    enum Look { Quiet, Primary, Side }

    /// A button in the app's own look. Still a Button, so keyboard, screen readers and dialogs treat it as one.
    class Pill : Button
    {
        public Look Look; public string Picture; public bool Active;
        bool over, down;

        public Pill()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            Cursor = Cursors.Hand;
        }
        protected override void OnMouseEnter(EventArgs e) { over = true; base.OnMouseEnter(e); Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { over = down = false; base.OnMouseLeave(e); Invalidate(); }
        protected override void OnMouseDown(MouseEventArgs e) { down = true; base.OnMouseDown(e); Invalidate(); }
        protected override void OnMouseUp(MouseEventArgs e) { down = false; base.OnMouseUp(e); Invalidate(); }
        protected override void OnEnabledChanged(EventArgs e) { base.OnEnabledChanged(e); Invalidate(); }

        Font Face { get { return Look == Look.Side ? Theme.Small : Look == Look.Primary ? Theme.Bold : Font; } }

        public override Size GetPreferredSize(Size s)
        {
            if (Look == Look.Side) return new Size(Ui.Px(76), Ui.Px(62));
            return new Size(TextRenderer.MeasureText(Text, Face).Width + Ui.Px(26), Ui.Px(34));
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics; g.Clear(Parent == null ? Theme.Back : Parent.BackColor);
            Color back = Look == Look.Primary ? over ? Theme.AccentHot : Theme.Accent : Look == Look.Side ? Active ? Theme.Accent : over ? Theme.Raised : Theme.Side : over ? Theme.Line : Theme.Raised;
            Color text = Look == Look.Side && !Active && !over ? Theme.Faint : Theme.Text;
            if (!Enabled) { back = Theme.Card; text = Color.FromArgb(104, 115, 150); }
            var r = new RectangleF(0.5f, 0.5f, Width - 1.5f, Height - 1.5f);
            float d = Look == Look.Primary ? Height : Ui.Px(Look == Look.Side ? 16 : 12);
            if (down) r.Offset(0, 1);
            Theme.Fill(g, r, d, back);
            if (Focused && ShowFocusCues) using (var p = Theme.Round(r, d)) using (var pen = new Pen(Theme.Text, 1.4f)) g.DrawPath(pen, p);
            var t = new Rectangle(0, down ? 1 : 0, Width, Height);
            if (Look == Look.Side)
            {
                int s = Ui.Px(22);
                Theme.Icon(g, Picture, (Width - s) / 2f, Ui.Px(10), s, text);
                t = new Rectangle(0, Ui.Px(36), Width, Height - Ui.Px(36));
                Theme.Write(g, Text, Face, text, t, TextFormatFlags.HorizontalCenter | TextFormatFlags.Top);
            }
            else Theme.Write(g, Text, Face, text, t, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        }
    }

    /// A panel with round corners.
    class Card : Panel
    {
        public Card()
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            BackColor = Theme.Card;
        }
        protected override void OnPaintBackground(PaintEventArgs e)
        {
            e.Graphics.Clear(Parent == null ? Theme.Back : Parent.BackColor);
            Theme.Fill(e.Graphics, new RectangleF(0, 0, Width - 1, Height - 1), Ui.Px(20), BackColor);
        }
    }

    /// The rounded box around a text field.
    class Input : Panel
    {
        public readonly TextBox Box;
        public Input(TextBox b)
        {
            SetStyle(ControlStyles.UserPaint | ControlStyles.AllPaintingInWmPaint | ControlStyles.OptimizedDoubleBuffer | ControlStyles.ResizeRedraw, true);
            Box = b; b.BorderStyle = BorderStyle.None; b.BackColor = Theme.Raised; b.ForeColor = Theme.Text; b.Font = Ui.Font;
            Height = Ui.Px(34); MinimumSize = new Size(Ui.Px(60), Ui.Px(34)); Cursor = Cursors.IBeam;
            Controls.Add(b);
            b.GotFocus += (s, e) => Invalidate(); b.LostFocus += (s, e) => Invalidate();
            Click += (s, e) => b.Focus();
        }
        protected override void OnLayout(LayoutEventArgs e)
        {
            base.OnLayout(e);
            if (Box != null) Box.SetBounds(Ui.Px(12), (Height - Box.Height) / 2, Math.Max(10, Width - Ui.Px(24)), Box.Height);
        }
        protected override void OnPaint(PaintEventArgs e)
        {
            e.Graphics.Clear(Parent == null ? Theme.Back : Parent.BackColor);
            var r = new RectangleF(0.5f, 0.5f, Width - 1.5f, Height - 1.5f);
            Theme.Fill(e.Graphics, r, Ui.Px(12), Theme.Raised);
            if (Box.Focused) using (var p = Theme.Round(r, Ui.Px(12))) using (var pen = new Pen(Theme.AccentHot, 1.5f)) e.Graphics.DrawPath(pen, p);
        }
    }

    /// Room for a selection box. The box tells the layout the height that fits its font, not the one it really has.
    class Slot : Panel
    {
        public Slot(ComboBox c) { Height = Ui.Px(28) + 8; Controls.Add(c); }
        protected override void OnLayout(LayoutEventArgs e)
        {
            base.OnLayout(e); if (Controls.Count == 0) return;
            var c = Controls[0]; c.SetBounds(0, Math.Max(0, (Height - c.Height) / 2), Width, 0, BoundsSpecified.Location | BoundsSpecified.Width);
        }
    }

    /// A selection box drawn like the text fields.
    class Combo : ComboBox
    {
        bool over;
        public Combo()
        {
            DropDownStyle = ComboBoxStyle.DropDownList; DrawMode = DrawMode.OwnerDrawFixed; FlatStyle = FlatStyle.Flat;
            BackColor = Theme.Raised; ForeColor = Theme.Text; Font = Ui.Font; ItemHeight = Ui.Px(28); // last: a new font resets it
        }
        protected override void OnMouseEnter(EventArgs e) { over = true; base.OnMouseEnter(e); Invalidate(); }
        protected override void OnMouseLeave(EventArgs e) { over = false; base.OnMouseLeave(e); Invalidate(); }
        protected override void OnGotFocus(EventArgs e) { base.OnGotFocus(e); Invalidate(); }
        protected override void OnLostFocus(EventArgs e) { base.OnLostFocus(e); Invalidate(); }

        protected override void OnDrawItem(DrawItemEventArgs e)
        {
            if (e.Index < 0) return;
            bool hot = (e.State & DrawItemState.Selected) != 0 && (e.State & DrawItemState.ComboBoxEdit) == 0;
            using (var b = new SolidBrush(hot ? Theme.Accent : Theme.Raised)) e.Graphics.FillRectangle(b, e.Bounds);
            var r = e.Bounds; r.X += Ui.Px(10); r.Width -= Ui.Px(12);
            Theme.Write(e.Graphics, GetItemText(Items[e.Index]), Font, Theme.Text, r, TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        }

        protected override void WndProc(ref Message m)
        {
            base.WndProc(ref m);
            if (m.Msg != 0xF || Width < 4 || Height < 4) return;
            // Windows has drawn its own idea of a flat box; put ours on top, in one go so nothing flickers.
            using (var g = Graphics.FromHwnd(Handle)) using (var buffer = BufferedGraphicsManager.Current.Allocate(g, new Rectangle(0, 0, Width, Height)))
            {
                var o = buffer.Graphics; o.Clear(Parent == null ? Theme.Back : Parent.BackColor);
                var r = new RectangleF(0.5f, 0.5f, Width - 1.5f, Height - 1.5f);
                Theme.Fill(o, r, Ui.Px(12), over && Enabled ? Theme.Line : Theme.Raised);
                if (Focused) using (var p = Theme.Round(r, Ui.Px(12))) using (var pen = new Pen(Theme.AccentHot, 1.5f)) o.DrawPath(pen, p);
                Theme.Write(o, SelectedIndex < 0 ? "" : GetItemText(SelectedItem), Font, Enabled ? Theme.Text : Theme.Faint, new Rectangle(Ui.Px(10), 0, Width - Ui.Px(38), Height), TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
                float x = Width - Ui.Px(20), y = Height / 2f - 1, a = Ui.Px(4);
                using (var pen = new Pen(Theme.Faint, 1.8f)) o.DrawLines(pen, new[] { new PointF(x - a, y - a / 2), new PointF(x, y + a / 2), new PointF(x + a, y - a / 2) });
                buffer.Render(g);
            }
        }
    }

    /// One figure with a caption, and either a bar or a line of text below.
    class Figure : Card
    {
        string head = "", big = "", note = ""; double part = -1; Color colour = Theme.Accent;
        public void Show(string h, string b, string n, double p, Color c)
        {
            if (h == head && b == big && n == note && p == part && c == colour) return;
            head = h; big = b; note = n; part = p; colour = c; AccessibleName = h + ": " + b + ". " + n; Invalidate();
        }
        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics; int x = Ui.Px(14), w = Width - 2 * x, top = Ui.Px(78);
            Theme.Write(g, head, Theme.Small, Theme.Faint, new Rectangle(x, Ui.Px(14), w, Ui.Px(20)), TextFormatFlags.SingleLine | TextFormatFlags.NoPadding);
            // A smaller figure is better than half of one.
            var font = Theme.Big; float size = font.Size;
            while (Theme.Width(big, font) > w && size > Theme.Big.Size / 2) { if (font != Theme.Big) font.Dispose(); size -= 1; font = new Font(Theme.Big.FontFamily, size, Theme.Big.Style); }
            Theme.Write(g, big, font, Theme.Text, new Rectangle(x, Ui.Px(34), w, Ui.Px(42)), TextFormatFlags.SingleLine | TextFormatFlags.NoPadding | TextFormatFlags.VerticalCenter);
            if (font != Theme.Big) font.Dispose();
            Theme.Write(g, note, Theme.Small, Theme.Faint, new Rectangle(x, top, w, Height - Ui.Px(part < 0 ? 10 : 26) - top), TextFormatFlags.WordBreak | TextFormatFlags.NoPadding);
            if (part < 0) return;
            var bar = new RectangleF(x, Height - Ui.Px(22), w, Ui.Px(6));
            Theme.Fill(g, bar, bar.Height, Theme.Line);
            if (part > 0) { bar.Width = Math.Max(bar.Height, (float)(w * part)); Theme.Fill(g, bar, bar.Height, colour); }
        }
    }

    /// Temperature of every frame as bars. The marked frame is white; a click selects the frame.
    class Bars : Card
    {
        public class Bar { public Frame Frame; public string Name; public double Value; public bool Marked, Hot; }
        List<Bar> bars = new List<Bar>(); int over = -1;
        public event Action<Frame> Picked;

        public Bars() { BackColor = Theme.Accent; }
        public void Show(List<Bar> b)
        {
            if (b.Count == bars.Count && b.Zip(bars, (x, y) => x.Frame == y.Frame && x.Name == y.Name && Math.Round(x.Value) == Math.Round(y.Value) && x.Marked == y.Marked && x.Hot == y.Hot).All(v => v)) return;
            bars = b; AccessibleName = "Temperature: " + string.Join(", ", b.Select(x => x.Name + " " + x.Value.ToString("0") + " degrees")); Invalidate();
        }
        float Step { get { return (Width - Ui.Px(36)) / (float)Math.Max(1, bars.Count); } }
        /// What tells the frames apart: of "Frame 1" and "Frame 2" only the number.
        public static List<string> Short(List<string> names)
        {
            var first = names.Count < 2 ? "" : names[0].Substring(0, names[0].LastIndexOf(' ') + 1);
            return first != "" && names.All(n => n.StartsWith(first) && n.Length > first.Length) ? names.Select(n => n.Substring(first.Length)).ToList() : names;
        }
        int At(int x) { int i = (int)Math.Floor((x - Ui.Px(18)) / Step); return i >= 0 && i < bars.Count ? i : -1; }
        protected override void OnMouseMove(MouseEventArgs e) { base.OnMouseMove(e); int i = At(e.X); if (i != over) { over = i; Cursor = i < 0 ? Cursors.Default : Cursors.Hand; Invalidate(); } }
        protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); over = -1; Invalidate(); }
        protected override void OnMouseClick(MouseEventArgs e) { base.OnMouseClick(e); int i = At(e.X); if (i >= 0 && Picked != null) Picked(bars[i].Frame); }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics; int x0 = Ui.Px(18); var pale = Color.FromArgb(214, 223, 255);
            Theme.Write(g, "Temperature of the frames", Theme.Bold, Theme.Text, new Rectangle(x0, Ui.Px(12), Width - 2 * x0, Ui.Px(22)));
            if (bars.Count == 0) { Theme.Write(g, "Shown once frames have been found.", Theme.Small, pale, new Rectangle(x0, Ui.Px(38), Width - 2 * x0, Ui.Px(22))); return; }
            float top = Ui.Px(56), floor = Height - Ui.Px(28), step = Step, w = Math.Min(step * 0.56f, Ui.Px(30));
            var names = Short(bars.Select(b => b.Name).ToList());
            // From 20 degrees, about room temperature, to 90, where the Pi slows down.
            for (int i = 0; i < bars.Count; i++)
            {
                var b = bars[i]; float mid = x0 + step * (i + 0.5f), h = (float)Math.Max(0.04, Math.Min(1, (b.Value - 20) / 70)) * (floor - top);
                bool strong = b.Marked || i == over;
                Theme.Fill(g, new RectangleF(mid - w / 2, floor - h, w, h), Ui.Px(8), b.Hot ? Theme.Warn : strong ? Color.White : Color.FromArgb(132, 158, 255));
                var t = new Rectangle((int)(mid - step / 2), 0, (int)step, Ui.Px(18));
                t.Y = (int)(floor - h) - Ui.Px(19); Theme.Write(g, b.Value.ToString("0") + "°", Theme.Small, strong ? Color.White : pale, t, TextFormatFlags.HorizontalCenter | TextFormatFlags.NoPadding);
                t.Y = (int)floor + Ui.Px(5); Theme.Write(g, Theme.Fit(names[i], Theme.Small, t.Width - Ui.Px(1)), Theme.Small, strong ? Color.White : pale, t, TextFormatFlags.HorizontalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPadding);
            }
        }
    }

    /// Everything about the selected frame, at the right.
    class Details : Card
    {
        string title = "", text = "", shape = ""; Health health = Health.Unknown; List<string[]> rows = new List<string[]>();
        public void Show(string t, Health h, string s, List<string[]> r, string o = "")
        {
            if (t == title && o == shape && h == health && s == text && r.Count == rows.Count && r.Zip(rows, (a, b) => a[0] == b[0] && a[1] == b[1]).All(v => v)) return;
            title = t; shape = o; health = h; text = s; rows = r; AccessibleName = t + ". " + s + ". " + string.Join(", ", r.Select(x => x[0] + " " + x[1])); Invalidate();
        }
        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics; int x = Ui.Px(20), w = Width - 2 * x, y = Ui.Px(18), d = health == Health.Unknown ? 0 : Ui.Px(12);
            if (d > 0) Theme.Dot(g, x, y + Ui.Px(8), d, Theme.Light(health));
            int left = d > 0 ? d + Ui.Px(8) : 0;
            var name = Theme.Fit(title, Theme.Title, w - left - Ui.Px(28));
            Theme.Write(g, name, Theme.Title, Theme.Text, new Rectangle(x + left, y, w - left, Ui.Px(30)), TextFormatFlags.SingleLine);
            Theme.Shape(g, x + left + Theme.Width(name, Theme.Title) + Ui.Px(12), y + Ui.Px(14), shape, Theme.Faint);
            y += Ui.Px(36);
            if (text != "")
            {
                int most = Math.Max(Ui.Px(40), Height - y - rows.Count * Ui.Px(44) - Ui.Px(20));
                int h = Math.Min(most, TextRenderer.MeasureText(g, text, Font, new Size(w, 9999), TextFormatFlags.WordBreak | TextFormatFlags.NoPrefix).Height);
                Theme.Write(g, text, Font, health == Health.Unhealthy ? Theme.Warn : health == Health.Unreachable ? Theme.Bad : Theme.Faint, new Rectangle(x, y, w, h), TextFormatFlags.WordBreak);
                y += h + Ui.Px(12);
            }
            foreach (var r in rows)
            {
                if (y + Ui.Px(40) > Height) break;
                using (var p = new Pen(Theme.Line)) g.DrawLine(p, x, y, x + w, y);
                Theme.Write(g, r[0], Theme.Small, Theme.Faint, new Rectangle(x, y + Ui.Px(5), w, Ui.Px(17)), TextFormatFlags.SingleLine | TextFormatFlags.NoPadding);
                Theme.Write(g, r[1], Font, Theme.Text, new Rectangle(x, y + Ui.Px(21), w, Ui.Px(20)), TextFormatFlags.SingleLine | TextFormatFlags.NoPadding);
                y += Ui.Px(46);
            }
        }
    }
}
