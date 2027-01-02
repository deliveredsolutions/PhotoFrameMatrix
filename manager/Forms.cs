using System;
using System.Collections.Generic;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Net;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace PhotoFrameManager
{
    using Json = Dictionary<string, object>;

    static class Ui
    {
        public static readonly Font Font = new Font("Segoe UI", 9.75f);
        static readonly float Scale = GetScale();
        static float GetScale() { using (var g = Graphics.FromHwnd(IntPtr.Zero)) return Math.Max(1f, g.DpiX / 96f); }
        /// Sizes are written for 100% display scaling; text grows with the scaling, so boxes must too.
        public static int Px(int v) { return (int)Math.Round(v * Scale); }
        public static int TextWidth(string t) { return TextRenderer.MeasureText(t, Font).Width; }

        public static Pill Button(string text, EventHandler click, Look look = Look.Quiet)
        {
            var b = new Pill { Text = text, Look = look, AutoSize = true, Margin = new Padding(0, 0, Px(8), Px(8)) };
            if (click != null) b.Click += click;
            return b;
        }
        public static Label Label(string text) { return new Label { Text = text, AutoSize = true, Anchor = AnchorStyles.Left, Margin = new Padding(0, 6, 12, 6) }; }
        public static Label Hint(string text) { return new Label { Text = text, AutoSize = true, Tag = "wrap", ForeColor = Theme.Faint, Margin = new Padding(0, 0, 0, 10) }; }
        public static void Error(IWin32Window w, string m) { using (var f = new MessageForm(m, false)) f.ShowDialog(w); }
        public static bool Ask(IWin32Window w, string m) { using (var f = new MessageForm(m, true)) return f.ShowDialog(w) == DialogResult.OK; }
        public static void Dialog(Form f, string title)
        {
            f.Text = title; f.Font = Font; f.FormBorderStyle = FormBorderStyle.Sizable; f.MinimizeBox = false; f.ShowInTaskbar = false; f.ShowIcon = false;
            f.StartPosition = FormStartPosition.CenterParent; Theme.TitleBar(f);
        }

        /// Fills a dialog: content that stretches and scrolls, and a footer that is always visible.
        public static void Fill(Form f, TableLayoutPanel content, int width, params Control[] footer)
        {
            int pad = Px(16);
            content.ColumnStyles.Clear(); content.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            content.AutoSize = true; content.AutoSizeMode = AutoSizeMode.GrowAndShrink; content.Dock = DockStyle.Top;
            var scroll = new Panel { AutoScroll = true, Dock = DockStyle.Fill, Margin = Padding.Empty, Padding = new Padding(pad, pad, pad, 0) };
            scroll.Controls.Add(content); Theme.Scrollbars(scroll);
            var bottom = new TableLayoutPanel { AutoSize = true, AutoSizeMode = AutoSizeMode.GrowAndShrink, ColumnCount = 1, Dock = DockStyle.Fill, Margin = Padding.Empty, Padding = new Padding(pad, 0, pad, pad) };
            bottom.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            foreach (var c in footer) bottom.Controls.Add(c);
            var all = new TableLayoutPanel { Dock = DockStyle.Fill, ColumnCount = 1, Margin = Padding.Empty };
            all.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            all.RowStyles.Add(new RowStyle(SizeType.Percent, 100)); all.RowStyles.Add(new RowStyle(SizeType.AutoSize));
            all.Controls.Add(scroll); all.Controls.Add(bottom);
            f.Controls.Add(all);

            var area = Screen.FromPoint(Cursor.Position).WorkingArea;
            width = Math.Min(width, area.Width - Px(40));
            f.ClientSize = new Size(width, Px(300));
            Action wrap = () => { Wrap(content, scroll.ClientSize.Width - 2 * pad); Wrap(bottom, f.ClientSize.Width - 2 * pad); };
            wrap(); f.PerformLayout();
            int bar = SystemInformation.VerticalScrollBarWidth;
            int height = content.GetPreferredSize(new Size(width - 2 * pad, 0)).Height + pad + bottom.GetPreferredSize(new Size(width, 0)).Height + Px(12);
            bool fits = height <= area.Height - Px(60);
            f.ClientSize = new Size(fits ? width : Math.Min(width + bar, area.Width - Px(40)), fits ? height : area.Height - Px(60));
            f.MinimumSize = new Size(Math.Min(f.Width, Px(520)), Math.Min(f.Height, Px(320)));
            wrap();
            scroll.ClientSizeChanged += (s, e) => wrap();
        }

        /// Long explanations wrap at the current width of the window.
        static void Wrap(Control c, int width)
        {
            foreach (Control x in c.Controls)
            {
                var fields = x as Fields;
                if (fields != null) Wrap(fields, width - fields.LabelWidth);
                else if ("wrap".Equals(x.Tag)) x.MaximumSize = new Size(Math.Max(Px(120), width - x.Margin.Horizontal), 0);
            }
        }

        public static FlowLayoutPanel Buttons(Form f, string ok, Action accept)
        {
            var p = new FlowLayoutPanel { AutoSize = true, FlowDirection = FlowDirection.RightToLeft, Dock = DockStyle.Fill, Margin = new Padding(0, 12, 0, 0) };
            var c = Button("Cancel", (s, e) => f.DialogResult = DialogResult.Cancel);
            var o = Button(ok, (s, e) => accept(), Look.Primary);
            c.Margin = new Padding(8, 0, 0, 0); o.Margin = Padding.Empty;
            p.Controls.Add(c); p.Controls.Add(o);
            f.AcceptButton = o; f.CancelButton = c;
            return p;
        }
    }

    /// A message or a question.
    class MessageForm : Form
    {
        /// `other`: a third choice, answered as DialogResult.No.
        public MessageForm(string text, bool question, string ok = "OK", string other = null)
        {
            Ui.Dialog(this, "Photo Frame Manager");
            var t = new TableLayoutPanel { ColumnCount = 1 };
            t.Controls.Add(new Label { Text = text, AutoSize = true, Tag = "wrap", UseMnemonic = false, Margin = new Padding(0, 0, 0, 4) });
            var b = Ui.Buttons(this, ok, () => DialogResult = DialogResult.OK);
            if (other != null) { var o = Ui.Button(other, (s, e) => DialogResult = DialogResult.No); b.Controls[1].Margin = new Padding(8, 0, 0, 0); o.Margin = Padding.Empty; b.Controls.Add(o); }
            if (!question) { b.Controls.RemoveAt(0); CancelButton = AcceptButton; }
            Ui.Fill(this, t, Ui.Px(520), b);
            MinimumSize = Size.Empty;
        }
    }

    class Choice
    {
        public string Value, Text;
        public Choice(string v, string t) { Value = v; Text = t; }
        public override string ToString() { return Text; }

        public static readonly Choice[] Orientation = { new Choice("landscape", "Landscape"), new Choice("portrait", "Portrait") };
        public static readonly Choice[] Panel = {
            new Choice("10_1_inch", "10.1inch DSI LCD (C), 1280x800"),
            new Choice("10_1_inch_i2c1", "10.1inch DSI LCD (C), touch switch set to I2C1"),
            new Choice("10_1_inch_a", "10.1-DSI-TOUCH-A, 800x1280"),
            new Choice("10_1_inch_b", "10.1-DSI-TOUCH-B, 720x1280"),
            new Choice("ili79600", "10.1inch Raspberry Pi Touch Display 2, 1200x1920"),
            new Choice("hdmi", "HDMI monitor (for testing)") };
        public static readonly Choice[] Fit = {
            new Choice("auto", "Fill the screen unless much would be cut off"),
            new Choice("fill", "Always fill the screen"), new Choice("fit", "Always show the whole photo") };
        public static readonly Choice[] Caption = { new Choice("both", "Date and place"), new Choice("date", "Date only"), new Choice("place", "Place only"), new Choice("off", "No caption") };
    }

    /// The fields shared by "Settings" and "Prepare SD card". Reports only what was changed.
    class Fields : TableLayoutPanel
    {
        readonly Dictionary<string, Control> map = new Dictionary<string, Control>();
        readonly Dictionary<string, string> initial = new Dictionary<string, string>();
        /// Room for the longest label, and for the longest entry of any selection box.
        public int LabelWidth, ValueWidth = Ui.Px(420);
        const string Mixed = "(different values)";

        public Fields() { ColumnCount = 2; AutoSize = true; AutoSizeMode = AutoSizeMode.GrowAndShrink; Dock = DockStyle.Fill; Margin = Padding.Empty;
            ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize)); ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100)); }

        public void Head(string t)
        {
            var l = new Label { Text = t, AutoSize = true, Font = Theme.Title, Margin = new Padding(0, 14, 0, 4) };
            Controls.Add(l); SetColumnSpan(l, 2);
        }
        void Add(string key, string label, Control c)
        {
            LabelWidth = Math.Max(LabelWidth, Ui.TextWidth(label) + 16);
            map[key] = c;
            if (c is TextBox) c = new Input((TextBox)c); else if (c is ComboBox) c = new Slot((ComboBox)c);
            c.Anchor = AnchorStyles.Left | AnchorStyles.Right; c.Margin = new Padding(0, 3, 0, 3);
            Controls.Add(Ui.Label(label)); Controls.Add(c); initial[key] = Get(key);
        }
        public new void Text(string key, string label, bool secret = false) { Add(key, label, new TextBox { UseSystemPasswordChar = secret }); }
        public void Pick(string key, string label, Choice[] items)
        {
            var c = new Combo(); c.Items.AddRange(items);
            int widest = items.Max(i => Ui.TextWidth(i.Text)) + SystemInformation.VerticalScrollBarWidth + Ui.Px(40);
            c.DropDownWidth = widest; ValueWidth = Math.Max(ValueWidth, widest);
            Add(key, label, c);
        }
        public void Hint(string t) { Controls.Add(new Label { AutoSize = true, Text = "" }); Controls.Add(Ui.Hint(t)); }
        public int DialogWidth { get { return Math.Max(Ui.Px(760), LabelWidth + ValueWidth + Ui.Px(40)); } }
        public Control this[string key] { get { return map[key]; } }

        public string Get(string key)
        {
            var c = map[key] as ComboBox;
            if (c != null) { var ch = c.SelectedItem as Choice; return ch == null ? null : ch.Value; }
            return map[key].Text;
        }
        /// value null means: the selected frames differ.
        public void Set(string key, string value)
        {
            var c = map[key] as ComboBox;
            if (c != null)
            {
                foreach (var m in c.Items.Cast<Choice>().Where(x => x.Value == null).ToList()) c.Items.Remove(m);
                if (value == null) c.Items.Insert(0, new Choice(null, Mixed));
                c.SelectedItem = c.Items.Cast<Choice>().FirstOrDefault(x => x.Value == value);
            }
            else map[key].Text = value ?? Mixed;
            initial[key] = Get(key);
        }
        public bool Changed(string key) { return Get(key) != initial[key]; }
        /// Read-only rather than disabled: Windows draws disabled text fields in its own light grey.
        public void Disable(string key) { var t = (TextBox)map[key]; t.ReadOnly = true; t.TabStop = false; t.ForeColor = Theme.Faint; }

        /// Collect fields into the frame's JSON layout ("wifi.ssid" becomes {"wifi":{"ssid":..}}).
        public Json Collect(bool onlyChanged)
        {
            var r = new Json();
            foreach (var k in map.Keys.Where(k => !onlyChanged || Changed(k)))
            {
                object v = Get(k);
                if (v == null) continue;
                if (k.StartsWith("refresh_") || k == "sync_minutes")
                {
                    int n;
                    if (!int.TryParse((string)v, out n)) throw new FrameException("Please enter whole numbers for the times.");
                    v = n;
                }
                if (k == "flip") v = (string)v == "true";
                if (v is string && !k.EndsWith("password")) v = ((string)v).Trim();
                var p = k.Split('.');
                if (p.Length == 1) { r[k] = v; continue; }
                if (!r.ContainsKey(p[0])) r[p[0]] = new Json();
                ((Json)r[p[0]])[p[1]] = v;
            }
            if (r.ContainsKey("refresh_min") && r.ContainsKey("refresh_max") && (int)r["refresh_min"] > (int)r["refresh_max"])
                throw new FrameException("The shortest time must not be greater than the longest time.");
            return r;
        }

        public static readonly Choice[] Flip = { new Choice("false", "Normal"), new Choice("true", "Upside down (turn picture by 180°)") };
        /// caption: only for frames that know this setting (version 1.1 on); an older one would refuse the whole form.
        public void Common(string nasHint, bool caption = false)
        {
            Head("Display");
            Pick("orientation", "Orientation", Choice.Orientation);
            Pick("flip", "Mounting", Flip);
            Pick("panel", "Panel type", Choice.Panel);
            Pick("fit", "Photo shape", Choice.Fit);
            if (caption) Pick("caption", "Caption", Choice.Caption);
            Head("Slideshow");
            Text("refresh_min", "Shortest time (seconds)");
            Text("refresh_max", "Longest time (seconds)");
            Head("NAS");
            Text("nas.path", "Folder"); if (nasHint != null) Hint(nasHint);
            Text("nas.username", "User name"); Text("nas.password", "Password", true);
            Text("sync_minutes", "Look for changes every (minutes)");
            Head("Wi-Fi");
            Text("wifi.ssid", "Network name (SSID)"); Text("wifi.password", "Password", true);
            // The suggested folder follows the orientation, unless it was changed by hand.
            ((ComboBox)map["orientation"]).SelectedIndexChanged += (o, e) =>
            {
                var now = Get("orientation");
                if (now != null && Choice.Orientation.Any(x => Get("nas.path") == CardForm.DefaultPath(x.Value)))
                    map["nas.path"].Text = CardForm.DefaultPath(now);
            };
        }
    }

    class PasswordForm : Form
    {
        readonly TextBox box = new TextBox();
        public string Password { get { return box.Text; } }
        public PasswordForm(string current)
        {
            Ui.Dialog(this, "Fleet password");
            var t = new TableLayoutPanel { ColumnCount = 1 };
            t.Controls.Add(Ui.Hint("One password for all your frames. It goes onto every SD card you prepare and protects the settings, the stored " +
                "passwords and updates. Keep a copy: without it, frames can only be changed by preparing their SD cards again."));
            t.Controls.Add(new Input(box) { Anchor = AnchorStyles.Left | AnchorStyles.Right, Margin = Padding.Empty });
            var note = new Label { AutoSize = true, Tag = "wrap", Margin = new Padding(0, 8, 0, 8) };
            box.TextChanged += (s, e) =>
            {
                var good = Util.Strong(box.Text);
                note.Text = good ? "This password cannot be guessed." : "Somebody on your network could work out this password by trying many. One made by the app cannot be guessed.";
                note.ForeColor = good ? Theme.Good : Theme.Warn;
            };
            t.Controls.Add(note);
            t.Controls.Add(Ui.Button("Make a new one", (s, e) => box.Text = Util.NewPassword()));
            box.Text = current == "" ? Util.NewPassword() : current;
            Ui.Fill(this, t, Ui.Px(560), Ui.Buttons(this, "Save", () =>
            {
                if (box.Text.Length < 8) { Ui.Error(this, "Please use at least 8 characters."); return; }
                DialogResult = DialogResult.OK;
            }));
        }
    }

    class SettingsForm : Form
    {
        readonly Fields f = new Fields();
        public Json Change;
        public SettingsForm(List<Frame> frames, List<Json> cfgs)
        {
            Ui.Dialog(this, frames.Count == 1 ? "Settings of " + frames[0].Name : "Settings of " + frames.Count + " frames");
            f.Head("Frame"); f.Text("name", "Name");
            var caption = cfgs.All(c => c.ContainsKey("caption"));
            f.Common(null, caption);
            Func<Json, string, string> val = (c, k) =>
            {
                var p = k.Split('.');
                var s = p.Length == 1 ? Util.Str(c, k) : Util.Str(Util.Obj(c, p[0]), p[1]);
                return k == "flip" ? s.ToLowerInvariant() : s;
            };
            foreach (var k in new[] { "name", "orientation", "flip", "panel", "fit", "caption", "refresh_min", "refresh_max", "nas.path", "nas.username", "sync_minutes", "wifi.ssid" }.Where(k => caption || k != "caption"))
            {
                var v = cfgs.Select(c => val(c, k)).Distinct().ToList();
                f.Set(k, v.Count == 1 ? v[0] : null);
            }
            if (frames.Count > 1) f.Disable("name");
            f.Hint("Passwords stay as they are unless you type a new one. If a frame cannot join a new Wi-Fi network, it goes back to the previous one.");
            var t = new TableLayoutPanel { ColumnCount = 1 };
            t.Controls.Add(f);
            Ui.Fill(this, t, f.DialogWidth, Ui.Buttons(this, "Save", () =>
            {
                try { Change = f.Collect(true); } catch (FrameException e) { Ui.Error(this, e.Message); return; }
                DialogResult = Change.Count == 0 ? DialogResult.Cancel : DialogResult.OK;
            }));
        }
    }

    class CardForm : Form
    {
        public const string Label = "FRAMESETUP";
        readonly Fields f = new Fields();
        readonly ComboBox drive = new Combo();
        readonly Label result = new Label { AutoSize = true, Tag = "wrap", Margin = new Padding(0, 8, 0, 0) };
        readonly Store store;

        public CardForm(Store s)
        {
            store = s;
            Ui.Dialog(this, "Prepare SD card");
            var t = new TableLayoutPanel { ColumnCount = 1 };
            t.Controls.Add(Ui.Hint("First write the photo frame image to the card with Raspberry Pi Imager, then take the card out and put it back in. " +
                "If Windows offers to format a drive, choose Cancel."));
            var row = new TableLayoutPanel { AutoSize = true, ColumnCount = 3, Dock = DockStyle.Fill, Margin = Padding.Empty };
            row.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize)); row.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100)); row.ColumnStyles.Add(new ColumnStyle(SizeType.AutoSize));
            row.Controls.Add(Ui.Label("SD card")); row.Controls.Add(new Slot(drive) { Anchor = AnchorStyles.Left | AnchorStyles.Right }); row.Controls.Add(Ui.Button("Look again", (o, e) => Drives()));
            t.Controls.Add(row);
            f.Head("Frame"); f.Text("name", "Name");
            f.Common("Suggested from the orientation. Change it if your photos are elsewhere.");
            var d = new Json { { "name", "Frame 1" }, { "orientation", "landscape" }, { "flip", "false" }, { "panel", "10_1_inch" }, { "fit", "auto" },
                { "refresh_min", "20" }, { "refresh_max", "40" }, { "nas.path", DefaultPath("landscape") }, { "nas.username", "" }, { "nas.password", "" },
                { "sync_minutes", "15" }, { "wifi.ssid", "" }, { "wifi.password", "" } };
            foreach (var k in d.Keys) f.Set(k, store.Card.ContainsKey(k) ? Util.Str(store.Card, k) : Util.Str(d, k));
            t.Controls.Add(f);
            var b = Ui.Buttons(this, "Write to SD card", Write);
            b.Controls[0].Text = "Close";
            Ui.Fill(this, t, f.DialogWidth, result, b);
            Drives();
        }

        public static string DefaultPath(string o) { return @"\\10.10.1.254\photoframe\" + o; }

        void Drives()
        {
            drive.Items.Clear();
            foreach (var d in DriveInfo.GetDrives())
                try { if (d.IsReady && d.VolumeLabel == Label) drive.Items.Add(d.Name); }
                catch (IOException) { } catch (UnauthorizedAccessException) { }
            if (drive.Items.Count > 0) drive.SelectedIndex = 0;
            Say(drive.Items.Count > 0 ? "" : "No photo frame SD card found.", false);
        }

        void Say(string s, bool good) { result.Text = s; result.ForeColor = good ? Theme.Good : Theme.Bad; }

        public static void WriteSetup(string folder, Json setup, byte[] key)
        {
            setup["fleet_key"] = Util.Hex(key);
            File.WriteAllText(Path.Combine(folder, "frame-setup.json"), Util.ToJson(setup), new UTF8Encoding(false));
        }

        void Write()
        {
            try
            {
                if (drive.SelectedItem == null) { Drives(); return; }
                var j = f.Collect(false);
                if (Util.Str(j, "name") == "") throw new FrameException("Please give the frame a name.");
                int pw = f.Get("wifi.password").Length;
                if (f.Get("wifi.ssid") == "") throw new FrameException("Please enter the Wi-Fi network name.");
                if (pw != 0 && (pw < 8 || pw > 63)) throw new FrameException("A Wi-Fi password has 8 to 63 characters.");
                WriteSetup((string)drive.SelectedItem, j, Util.FleetKey(store.FleetPassword));
                var name = f.Get("name");
                foreach (var k in new[] { "orientation", "flip", "panel", "fit", "refresh_min", "refresh_max", "nas.path", "nas.username", "nas.password", "sync_minutes", "wifi.ssid", "wifi.password" })
                    store.Card[k] = f.Get(k);
                store.Card["name"] = Next(name);
                store.Save();
                Say("Card for \"" + name + "\" is ready. Eject it, put it into the frame and switch the frame on. The form is now set for the next card.", true);
                f.Set("name", Next(name));
                drive.Items.Clear();
            }
            catch (Exception e) when (e is FrameException || e is IOException || e is UnauthorizedAccessException) { Say(e.Message, false); }
        }

        /// "Frame 3" -> "Frame 4"
        public static string Next(string n)
        {
            var digits = new string(n.Reverse().TakeWhile(char.IsDigit).Reverse().ToArray());
            int v;
            return digits != "" && int.TryParse(digits, out v) ? n.Substring(0, n.Length - digits.Length) + (v + 1) : n;
        }
    }

    /// Orders the frame list by one column.
    public class RowOrder : System.Collections.IComparer
    {
        public int Column; public bool Descending;

        /// Numbers inside a text count as numbers: "Frame 2" before "Frame 10", also right for addresses and versions.
        public static int Natural(string a, string b)
        {
            int i = 0, j = 0;
            while (i < a.Length && j < b.Length)
            {
                int i0 = i, j0 = j, c;
                bool num = IsDigit(a[i]) && IsDigit(b[j]);
                if (num)
                {
                    while (i < a.Length && IsDigit(a[i])) i++;
                    while (j < b.Length && IsDigit(b[j])) j++;
                    string x = a.Substring(i0, i - i0).TrimStart('0'), y = b.Substring(j0, j - j0).TrimStart('0');
                    c = x.Length != y.Length ? x.Length.CompareTo(y.Length) : string.CompareOrdinal(x, y);
                }
                else
                {
                    do i++; while (i < a.Length && !IsDigit(a[i]));
                    do j++; while (j < b.Length && !IsDigit(b[j]));
                    c = string.Compare(a.Substring(i0, i - i0), b.Substring(j0, j - j0), StringComparison.CurrentCultureIgnoreCase);
                }
                if (c != 0) return c;
            }
            return (a.Length - i).CompareTo(b.Length - j);
        }
        static bool IsDigit(char c) { return c >= '0' && c <= '9'; }

        public int Compare(object x, object y)
        {
            ListViewItem a = (ListViewItem)x, b = (ListViewItem)y;
            if (Column == MainForm.StatusColumn)
            {
                // Worst first; the wording only decides among equals.
                int h = ((Frame)a.Tag).Health.CompareTo(((Frame)b.Tag).Health);
                if (h != 0) return Descending ? -h : h;
            }
            string s = a.SubItems[Column].Text ?? "", t = b.SubItems[Column].Text ?? "";
            // Frames without a value (switched off, say) stay at the end either way round.
            if ((s == "") != (t == "")) return s == "" ? 1 : -1;
            int c = Natural(s, t);
            if (c != 0) return Descending ? -c : c;
            c = Natural(a.Text ?? "", b.Text ?? "");
            return c != 0 ? c : string.CompareOrdinal(((Frame)a.Tag).Id, ((Frame)b.Tag).Id);
        }
    }

    public class MainForm : Form
    {
        readonly Store store = Store.Load();
        readonly Dictionary<string, Frame> frames = new Dictionary<string, Frame>();
        readonly ListView list = new ListView { View = View.Details, FullRowSelect = true, HideSelection = false, Dock = DockStyle.Fill, MultiSelect = true, BorderStyle = BorderStyle.None, BackColor = Theme.Card, ForeColor = Theme.Text };
        readonly TextBox nets = new TextBox();
        readonly Label state = new Label { AutoSize = true, ForeColor = Theme.Faint, Margin = new Padding(0, 6, 0, 0), Tag = "wrap" };
        readonly Button search;
        readonly Figure online = new Figure(), attention = new Figure(), photos = new Figure(), nas = new Figure();
        readonly Bars heat = new Bars();
        readonly Details details = new Details();
        ListViewItem under;
        readonly List<Button> needSelection = new List<Button>();
        readonly Timer timer = new Timer { Interval = 5000 };
        public const int ShowingColumn = 4, StatusColumn = 5, PowerColumn = 6;
        readonly RowOrder order = new RowOrder();
        byte[] key;
        bool searching, polling, rolling, asking;
        Release latest;
        DateTime asked = DateTime.MinValue;
        readonly Button updateAll, updateSelf;

        public MainForm()
        {
            Text = "Photo Frame Manager"; Font = Ui.Font; AutoScaleMode = AutoScaleMode.Font;
            using (var s = typeof(MainForm).Assembly.GetManifestResourceStream("icon")) if (s != null) Icon = new Icon(s, SystemInformation.IconSize);
            Theme.TitleBar(this);
            var area = Screen.PrimaryScreen.WorkingArea;
            ClientSize = new Size(Math.Min(Ui.Px(1440), area.Width - Ui.Px(40)), Math.Min(Ui.Px(820), area.Height - Ui.Px(60))); MinimumSize = new Size(Ui.Px(760), Ui.Px(480)); StartPosition = FormStartPosition.CenterScreen;
            foreach (var c in new[] { "Name:150", "Address:105", "Version:68", "Photos:68", "Now showing:130", "Status:240", "Power:72" })
                list.Columns.Add(c.Split(':')[0], Ui.Px(int.Parse(c.Split(':')[1])));
            // Last in the list, so that a stored sorting order keeps its meaning, but shown before the file name.
            list.Columns[PowerColumn].DisplayIndex = ShowingColumn;
            // The only way to give a list like this taller rows.
            list.SmallImageList = new ImageList { ImageSize = new Size(1, Ui.Px(38)) };
            Theme.Scrollbars(list);
            // The status column takes whatever width is left; where that is little, "Now showing" gives some up, or all.
            list.ClientSizeChanged += (s, e) =>
            {
                ColumnHeader showing = list.Columns[ShowingColumn], status = list.Columns[StatusColumn];
                int rest = list.ClientSize.Width - list.Columns.Cast<ColumnHeader>().Where(c => c != showing && c != status).Sum(c => c.Width);
                int show = rest < Ui.Px(280) ? 0 : rest < Ui.Px(400) ? Ui.Px(95) : rest > Ui.Px(560) ? Ui.Px(170) : Ui.Px(130), w = Math.Max(Ui.Px(130), rest - show);
                if (showing.Width != show) showing.Width = show;
                if (status.Width != w) status.Width = w;
            };
            list.OwnerDraw = true; list.ShowItemToolTips = true;
            // Protected in ListView, but the only way to redraw without flicker.
            typeof(Control).GetProperty("DoubleBuffered", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance).SetValue(list, true, null);
            list.DrawColumnHeader += DrawHeader;
            list.DrawItem += (s, e) => { };
            list.MouseMove += (s, e) => Over(list.GetItemAt(e.X, e.Y));
            list.MouseLeave += (s, e) => Over(null);
            list.DrawSubItem += DrawCell;
            foreach (ColumnHeader h in list.Columns) h.Tag = h.Text;
            order.Column = Math.Max(0, Math.Min(store.SortColumn, list.Columns.Count - 1)); order.Descending = store.SortDescending;
            ShowOrder();
            list.ColumnClick += (s, e) =>
            {
                order.Descending = e.Column == order.Column && !order.Descending;
                order.Column = e.Column;
                ShowOrder(); Sort();
                store.SortColumn = order.Column; store.SortDescending = order.Descending; store.Save();
            };
            list.SelectedIndexChanged += (s, e) => { Buttons(); Overview(); };
            list.DoubleClick += (s, e) => EditSettings();

            var side = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.TopDown, WrapContents = false, BackColor = Theme.Side, Margin = Padding.Empty, Padding = new Padding(Ui.Px(8), Ui.Px(14), 0, 0) };
            Action<string, string, Action> go = (t, icon, a) => side.Controls.Add(new Pill { Look = Look.Side, Text = t, Picture = icon, Active = a == null, TabStop = a != null, AutoSize = true, Margin = new Padding(0, 0, 0, Ui.Px(8)), Tag = a });
            go("Frames", "frames", null);
            go("SD card", "card", () => { using (var f = new CardForm(store)) f.ShowDialog(this); });
            go("Password", "key", ChangePassword);
            go("Updates", "update", () => CheckReleases(true));
            var tips = new ToolTip();
            foreach (Pill p in side.Controls) { var a = (Action)p.Tag; if (a != null) p.Click += (s, e) => a(); }
            tips.SetToolTip(side.Controls[1], "Prepare SD card"); tips.SetToolTip(side.Controls[2], "Fleet password"); tips.SetToolTip(side.Controls[3], "Check for updates");

            var top = new FlowLayoutPanel { Dock = DockStyle.Fill, AutoSize = true, Margin = new Padding(0, 0, 0, Ui.Px(8)) };
            top.Controls.Add(new Label { Text = "Frames", Font = Theme.Title, AutoSize = true, Margin = new Padding(0, Ui.Px(3), Ui.Px(24), 0) });
            var other = Ui.Label("Also search in"); other.ForeColor = Theme.Faint; other.Anchor = AnchorStyles.Top | AnchorStyles.Left; other.Margin = new Padding(0, Ui.Px(8), Ui.Px(8), 0); top.Controls.Add(other);
            top.Controls.Add(new Input(nets) { Width = Ui.Px(230), Margin = new Padding(0, 0, Ui.Px(8), Ui.Px(8)) });
            nets.Text = store.Networks; nets.AccessibleName = "Also search in";
            nets.KeyDown += (s, e) => { if (e.KeyCode == Keys.Enter) { e.SuppressKeyPress = true; DoSearch(); } };
            tips.SetToolTip(nets, "Networks this PC is not part of, for example the frames' VLAN: 10.10.20.0/24");
            search = Ui.Button("Search for frames", (s, e) => DoSearch());
            top.Controls.Add(search);
            updateSelf = Ui.Button("", (s, e) => UpdateSelf(), Look.Primary); updateSelf.Visible = false; top.Controls.Add(updateSelf);
            updateAll = Ui.Button("", (s, e) => UpdateAll(), Look.Primary); updateAll.Visible = false; top.Controls.Add(updateAll);

            var cards = new TableLayoutPanel { Dock = DockStyle.Fill, Height = Ui.Px(150), ColumnCount = 5, RowCount = 1, Margin = new Padding(0, 0, 0, Ui.Px(14)) };
            for (int i = 0; i < 4; i++) cards.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, Ui.Px(142)));
            cards.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            // The words in the first four need their room; the bars make do with what is left.
            cards.ClientSizeChanged += (s, e) =>
            {
                int w = Math.Max(Ui.Px(142), Math.Min(Ui.Px(190), cards.ClientSize.Width * 16 / 100));
                for (int i = 0; i < 4; i++) if ((int)cards.ColumnStyles[i].Width != w) cards.ColumnStyles[i].Width = w;
            };
            foreach (var c in new Control[] { online, attention, photos, nas, heat }) { c.Dock = DockStyle.Fill; c.Margin = new Padding(0, 0, c == heat ? 0 : Ui.Px(14), 0); cards.Controls.Add(c); }
            heat.Picked += f => { foreach (ListViewItem i in list.Items) { i.Selected = i.Tag == f; if (i.Selected) i.EnsureVisible(); } list.Focus(); };

            var table = new Card { Dock = DockStyle.Fill, Margin = Padding.Empty, Padding = new Padding(Ui.Px(10), Ui.Px(8), Ui.Px(10), Ui.Px(10)) };
            table.Controls.Add(list);

            var bottom = new FlowLayoutPanel { Dock = DockStyle.Fill, AutoSize = true, Margin = new Padding(0, Ui.Px(14), 0, 0) };
            Action<string, Action> add = (t, a) => { var b = Ui.Button(t, (s, e) => a()); needSelection.Add(b); bottom.Controls.Add(b); };
            add("Settings...", EditSettings);
            add("Show name on frame", () => Each("identify"));
            add("Next photo", () => Each("next"));
            add("Copy photos now", () => Each("sync"));
            add("Restart", () => { if (Ui.Ask(this, "Restart " + Names(Selected()) + "?")) Each("reboot"); });
            add("Install update...", InstallUpdate);
            add("Log...", ShowLog);

            var middle = new TableLayoutPanel { Dock = DockStyle.Fill, Margin = Padding.Empty, Padding = new Padding(Ui.Px(18), Ui.Px(16), Ui.Px(18), Ui.Px(10)), ColumnCount = 1 };
            middle.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));
            var figures = new RowStyle(SizeType.Absolute, Ui.Px(176));
            foreach (var h in new[] { new RowStyle(SizeType.AutoSize), figures, new RowStyle(SizeType.Percent, 100), new RowStyle(SizeType.AutoSize), new RowStyle(SizeType.AutoSize) }) middle.RowStyles.Add(h);
            foreach (var c in new Control[] { top, cards, table, bottom, state }) middle.Controls.Add(c);

            var all = new TableLayoutPanel { Dock = DockStyle.Fill, Margin = Padding.Empty, ColumnCount = 3, RowCount = 1 };
            var panel = new ColumnStyle(SizeType.Absolute, Ui.Px(300));
            all.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, Ui.Px(92))); all.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100)); all.ColumnStyles.Add(panel);
            details.Dock = DockStyle.Fill; details.Margin = new Padding(0, Ui.Px(16), Ui.Px(18), Ui.Px(18));
            all.Controls.Add(side); all.Controls.Add(middle); all.Controls.Add(details);
            Controls.Add(all);
            // In a small window the list matters most.
            Action arrange = () =>
            {
                bool wide = ClientSize.Width >= Ui.Px(1240), high = ClientSize.Height >= Ui.Px(600);
                panel.Width = wide ? Ui.Px(300) : 0; details.Visible = wide;
                figures.Height = high ? Ui.Px(176) : 0; cards.Visible = high;
            };
            arrange(); ClientSizeChanged += (s, e) => arrange();
            Buttons();
            timer.Tick += (s, e) => { Poll(); if (DateTime.UtcNow - asked > TimeSpan.FromHours(4)) CheckReleases(false); };
            Shown += (s, e) =>
            {
                if (store.FleetPassword == "" && !AskPassword()) { Close(); return; }
                key = Util.FleetKey(store.FleetPassword);
                DoSearch(); timer.Start(); CheckReleases(false);
            };
            FormClosing += (s, e) =>
            {
                if (rolling && !Ui.Ask(this, "An update is being installed. Close anyway? The frames stay safe, but the remaining ones are not updated.")) e.Cancel = true;
            };
        }

        bool AskPassword()
        {
            using (var f = new PasswordForm(store.FleetPassword))
            {
                if (f.ShowDialog(this) != DialogResult.OK) return false;
                store.FleetPassword = f.Password; store.Save(); key = Util.FleetKey(f.Password);
                return true;
            }
        }

        /// The same form, but once there are frames that use the present password, they can be given the new one.
        async void ChangePassword()
        {
            if (rolling) { Ui.Error(this, "An update is being installed. Please wait until it is done."); return; }
            var behind = frames.Values.Where(f => !f.KeyOk).ToList();
            if (store.OldPassword != "" && behind.Count > 0 && Ui.Ask(this, "The new fleet password has not reached every frame yet: " + string.Join(", ", behind.Select(f => f.Name)) + ".\n\nGive it to them now?"))
            { await GivePassword(behind, store.OldPassword); return; }
            string old = store.FleetPassword, now;
            using (var f = new PasswordForm(old)) { if (f.ShowDialog(this) != DialogResult.OK || f.Password == old) return; now = f.Password; }
            var mine = frames.Values.Where(f => f.KeyOk).ToList();
            var give = DialogResult.No;
            if (mine.Count > 0)
            {
                var off = mine.Where(f => f.Note != "").Select(f => f.Name).ToList();
                var text = "Change the password on " + (mine.Count == 1 ? "\"" + mine[0].Name + "\"" : "all " + mine.Count + " frames") + " too?\n\n" +
                    "Write the new password down first:\n" + now + "\n\nAfterwards, enter it in the Android app as well. SD cards prepared earlier still carry the old one." +
                    (off.Count == 0 ? "" : "\n\nNot reachable at the moment: " + string.Join(", ", off) + ". Better switch them on first. Those that miss it can be given the password later, from here.");
                using (var f = new MessageForm(text, true, "Change on the frames", "Only in this app")) give = f.ShowDialog(this);
                if (give != DialogResult.OK && give != DialogResult.No) return;
            }
            // Saved before the first frame changes: whatever happens, no password gets lost.
            store.OldPassword = give == DialogResult.OK ? old : ""; store.FleetPassword = now; store.Save(); key = Util.FleetKey(now);
            if (give == DialogResult.OK) await GivePassword(mine, old); else DoSearch();
        }

        async Task GivePassword(List<Frame> fs, string old)
        {
            byte[] from = Util.FleetKey(old), to = key;
            state.Text = "Changing the password...";
            var bad = await Task.WhenAll(fs.Select(f => Task.Run(() => f.Rekey(from, to))));
            for (int i = 0; i < fs.Count; i++) { fs[i].KeyOk = bad[i] == null; if (bad[i] == null) fs[i].Note = ""; }
            var left = fs.Where((f, i) => bad[i] != null).ToList();
            if (left.Count == 0) { store.OldPassword = ""; store.Save(); }
            state.Text = fs.Count - left.Count + " of " + fs.Count + " frames have the new password."; Redraw(); DoSearch();
            if (left.Count > 0) Ui.Error(this, "These frames still have the previous password:\n" + string.Join("\n", fs.Select((f, i) => bad[i] == null ? null : f.Name + ": " + bad[i]).Where(x => x != null)) +
                "\n\nSwitch them on, then choose Password again to give them the new one.");
        }

        List<Frame> Selected() { return list.SelectedItems.Cast<ListViewItem>().Select(i => (Frame)i.Tag).ToList(); }
        static string Names(List<Frame> f) { return f.Count == 1 ? "\"" + f[0].Name + "\"" : f.Count + " frames"; }
        void Buttons() { foreach (var b in needSelection) b.Enabled = list.SelectedItems.Count > 0; }

        async void DoSearch()
        {
            if (searching) return;
            List<IPAddress> others;
            try { others = Search.Expand(nets.Text); }
            catch (FrameException e) { Ui.Error(this, e.Message); return; }
            if (store.Networks != nets.Text) { store.Networks = nets.Text; store.Save(); }
            searching = true; search.Enabled = false; state.Text = "Searching...";
            others.AddRange(frames.Values.Select(f => IPAddress.Parse(f.Ip)));
            var k = key;
            try
            {
                foreach (var f in await Task.Run(() => Search.Run(k, others)))
                {
                    Frame old;
                    if (!frames.TryGetValue(f.Id, out old)) { frames[f.Id] = f; continue; }
                    old.Ip = f.Ip; old.Port = f.Port; old.KeyOk = f.KeyOk; old.Seen = f.Seen;
                }
                state.Text = frames.Count == 0
                    ? "No frames found. Are they on another network (VLAN)? Then enter it above, for example 10.10.20.0/24."
                    : frames.Count + (frames.Count == 1 ? " frame" : " frames") + " found.";
            }
            catch (System.Net.Sockets.SocketException e) { state.Text = "Search failed: " + e.Message; }
            searching = false; search.Enabled = true;
            Redraw(); Poll();
        }

        async void Poll()
        {
            if (polling || IsDisposed) return;
            polling = true;
            var k = key;
            await Task.WhenAll(frames.Values.Where(f => f.KeyOk && f.Busy == null).Select(f => Task.Run(() =>
            {
                f.Poll(k);
            })));
            polling = false;
            if (!IsDisposed) Redraw();
        }

        void Over(ListViewItem i)
        {
            if (i == under) return;
            var old = under; under = i;
            if (old != null && old.ListView == list) list.Invalidate(old.Bounds);
            if (i != null) list.Invalidate(i.Bounds);
        }

        void DrawHeader(object sender, DrawListViewColumnHeaderEventArgs e)
        {
            using (var b = new SolidBrush(Theme.Card)) e.Graphics.FillRectangle(b, e.Bounds);
            using (var p = new Pen(Theme.Line)) e.Graphics.DrawLine(p, e.Bounds.Left, e.Bounds.Bottom - 1, e.Bounds.Right, e.Bounds.Bottom - 1);
            var r = e.Bounds; r.X += Ui.Px(8); r.Width -= Ui.Px(8);
            Theme.Write(e.Graphics, e.Header.Text, Theme.Small, e.ColumnIndex == order.Column ? Theme.Text : Theme.Faint, r, TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine);
        }

        void DrawCell(object sender, DrawListViewSubItemEventArgs e)
        {
            var g = e.Graphics; var f = (Frame)e.Item.Tag;
            // For the first column Windows reports the whole row.
            var r = e.Bounds; if (e.ColumnIndex == 0) r.Width = list.Columns[0].Width;
            using (var b = new SolidBrush(e.Item.Selected ? Theme.Raised : e.Item == under ? Color.FromArgb(37, 46, 75) : Theme.Card)) g.FillRectangle(b, r);
            if (e.ColumnIndex == 0 && e.Item.Selected) Theme.Fill(g, new RectangleF(r.X, r.Y + Ui.Px(8), Ui.Px(3), r.Height - Ui.Px(16)), Ui.Px(3), Theme.AccentHot);
            int x = r.X + Ui.Px(8);
            if (e.ColumnIndex == StatusColumn)
            {
                int d = Ui.Px(11);
                Theme.Dot(g, x, r.Y + (r.Height - d) / 2f, d, Theme.Light(f.Health));
                x += d + Ui.Px(6);
            }
            if (e.ColumnIndex == 0)
            {
                // The name, and after it how the frame hangs.
                x += Ui.Px(3); // in line with the heading and the other columns
                var name = Theme.Fit(e.SubItem.Text, Theme.Bold, r.Right - x - Ui.Px(28));
                TextRenderer.DrawText(g, name, Theme.Bold, new Rectangle(x, r.Y, Math.Max(0, r.Right - x), r.Height), e.Item.ForeColor, TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding);
                Theme.Shape(g, x + Theme.Width(name, Theme.Bold) + Ui.Px(8), r.Y + r.Height / 2, f.Orientation, Theme.Faint);
                return;
            }
            TextRenderer.DrawText(g, e.SubItem.Text, list.Font, new Rectangle(x, r.Y, Math.Max(0, r.Right - x), r.Height), e.Item.ForeColor,
                TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix);
        }

        static double Number(Json j, string k)
        {
            double d;
            return double.TryParse(Util.Str(j, k), System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out d) ? d : double.NaN;
        }

        /// The figures above the list, and the details beside it.
        void Overview()
        {
            var all = list.Items.Cast<ListViewItem>().Select(i => (Frame)i.Tag).ToList(); int n = all.Count;
            var on = all.Where(f => f.KeyOk && f.Note == "" && f.Status != null).ToList();
            online.Show("Online", n == 0 ? "-" : on.Count + " of " + n, n == 0 ? "No frames found yet" : on.Count == n ? "All frames answer" : "Not reachable: " + string.Join(", ", all.Except(on).Select(f => f.Name)), n == 0 ? 0 : (double)on.Count / n, Theme.Good);
            var bad = all.Where(f => f.Health == Health.Unhealthy).ToList();
            attention.Show("Needs attention", n == 0 ? "-" : bad.Count.ToString(), n == 0 ? "" : bad.Count == 0 ? "Everything is fine" : string.Join(", ", bad.Select(f => f.Name)), n == 0 ? 0 : (double)bad.Count / n, Theme.Warn);
            Func<string, string> most = o => { var p = on.Where(f => f.Orientation == o).Select(f => Number(f.Status, "photos")).Where(v => !double.IsNaN(v)).ToList(); return p.Count == 0 ? null : p.Max().ToString("0") + " " + o; };
            // Frames of one orientation all hold the same photos, so adding them up would count each photo many times.
            var kinds = new[] { most("landscape"), most("portrait") }.Where(v => v != null).ToList();
            photos.Show("Photos", kinds.Count == 0 ? "-" : on.GroupBy(f => f.Orientation).Sum(g => g.Max(f => Math.Max(0, double.IsNaN(Number(f.Status, "photos")) ? 0 : Number(f.Status, "photos")))).ToString("0"), string.Join(", ", kinds), -1, Theme.Accent);
            var disk = Frame.NasOf(on); nas.Show("NAS", disk.Item1, n == 0 ? "" : disk.Item2, disk.Item3, disk.Item1 == "Problem" ? Theme.Warn : Theme.Good);
            var sel = Selected();
            heat.Show(on.Where(f => !double.IsNaN(Number(f.Status, "temperature"))).Select(f => new Bars.Bar { Frame = f, Name = f.Name, Value = Number(f.Status, "temperature"), Marked = sel.Contains(f), Hot = Number(f.Status, "temperature") >= 80 }).ToList());

            var rows = new List<string[]>();
            if (sel.Count != 1)
            {
                details.Show(sel.Count == 0 ? "No frame selected" : sel.Count + " frames selected", Health.Unknown, sel.Count == 0 ? n == 0 ? "" : "Click a frame to see its details." : string.Join(", ", sel.Select(f => f.Name)), rows);
                return;
            }
            var one = sel[0]; var st = one.Status;
            Action<string, string> row = (k, v) => { if (!string.IsNullOrEmpty(v)) rows.Add(new[] { k, v }); };
            if (st != null && one.Note == "")
            {
                row("Now showing", Util.Str(st, "showing"));
                double t = Number(st, "temperature"), up = Number(st, "uptime_secs"), free = Number(st, "free_mb"), signal = Number(st, "signal");
                row("Temperature", double.IsNaN(t) ? "" : t.ToString("0") + " °C");
                row("Supply voltage", one.Supply(false));
                row("Wi-Fi", Util.Str(st, "ssid") + (double.IsNaN(signal) || signal >= 0 ? "" : "  (" + signal + " dBm)"));
                row("Switched on for", double.IsNaN(up) ? "" : Util.Ago(up));
                row("Free on the SD card", double.IsNaN(free) ? "" : free >= 1024 ? (free / 1024).ToString("0.0") + " GB" : free + " MB");
            }
            row("Address", one.Ip);
            row("Version", one.Version + (Util.Str(st, "slot") == "" ? "" : ", system " + Util.Str(st, "slot")));
            row("Last update", Util.Str(st, "last_update"));
            details.Show(one.Name, one.Health, one.StatusText(), rows, one.Orientation);
        }

        void ShowOrder()
        {
            foreach (ColumnHeader h in list.Columns)
            {
                var t = (string)h.Tag + (h.Index == order.Column ? order.Descending ? " \u25BC" : " \u25B2" : "");
                if (h.Text != t) h.Text = t;
            }
        }

        void Sort()
        {
            // Only when something is out of place, so the regular refresh does not disturb the list.
            for (int i = 1; i < list.Items.Count; i++)
                if (order.Compare(list.Items[i - 1], list.Items[i]) > 0)
                {
                    list.ListViewItemSorter = order; list.Sort(); list.ListViewItemSorter = null;
                    return;
                }
        }

        void Redraw()
        {
            list.BeginUpdate();
            foreach (var f in frames.Values)
            {
                var i = list.Items.Cast<ListViewItem>().FirstOrDefault(x => x.Tag == f);
                if (i == null) { i = new ListViewItem(new string[7]) { Tag = f }; list.Items.Add(i); }
                var v = new[] { f.Name, f.Ip, f.Version, Util.Str(f.Status, "photos"), Util.Str(f.Status, "showing").Split('/').Last(), f.StatusText(), f.Note == "" ? f.Supply(true) : "" };
                for (int c = 0; c < v.Length; c++) if (i.SubItems[c].Text != v[c]) i.SubItems[c].Text = v[c];
                if (i.ToolTipText != f.Orientation) { i.ToolTipText = f.Orientation; list.Invalidate(i.Bounds); }
                if (f.Health != f.Drawn) { f.Drawn = f.Health; list.Invalidate(i.Bounds); }
                i.ForeColor = !f.KeyOk || (f.Note != "" && f.Busy == null) ? Theme.Faint : Theme.Text;
            }
            Sort();
            list.EndUpdate();
            Offers(); Overview();
        }

        /// Run something for each selected frame at the same time and report failures together.
        async Task ForEach(List<Frame> fs, Action<Connection> act)
        {
            var k = key;
            var errors = await Task.WhenAll(fs.Select(f => Task.Run(() =>
            {
                try { using (var c = f.Open(k)) act(c); return null; }
                catch (FrameException e) { return f.Name + ": " + e.Message; }
            })));
            var bad = errors.Where(e => e != null).ToList();
            if (bad.Count > 0) Ui.Error(this, string.Join("\n", bad));
            Poll();
        }

        async void Each(string cmd) { await ForEach(Selected(), c => c.Command(cmd)); }

        async void EditSettings()
        {
            var fs = Selected(); var k = key;
            if (fs.Count == 0) return;
            List<Json> cfg;
            try { cfg = (await Task.WhenAll(fs.Select(f => Task.Run(() => { using (var c = f.Open(k)) return (Json)c.Command("get_config"); })))).ToList(); }
            catch (FrameException e) { Ui.Error(this, e.Message); return; }
            using (var d = new SettingsForm(fs, cfg))
                if (d.ShowDialog(this) == DialogResult.OK)
                    await ForEach(fs, c => c.Command("set_config", new Json { { "set", d.Change } }));
        }

        async void ShowLog()
        {
            var f = Selected()[0]; var k = key; string text;
            try { text = await Task.Run(() => { using (var c = f.Open(k)) return Convert.ToString(c.Command("log")) + "\n\nPhotos that could not be read:\n" + string.Join("\n", ((object[])c.Command("unreadable")).Select(Convert.ToString)); }); }
            catch (FrameException e) { Ui.Error(this, e.Message); return; }
            var w = new Form { Text = "Log of " + f.Name, Font = Ui.Font, ClientSize = new Size(Ui.Px(960), Ui.Px(600)), StartPosition = FormStartPosition.CenterParent, ShowInTaskbar = false, ShowIcon = false, Padding = new Padding(Ui.Px(12)) };
            Theme.TitleBar(w);
            var box = new TextBox { BorderStyle = BorderStyle.None, BackColor = Theme.Back, ForeColor = Theme.Text, Multiline = true, ReadOnly = true, ScrollBars = ScrollBars.Both, WordWrap = false, Dock = DockStyle.Fill, Font = new Font("Consolas", 9.5f), Text = text.Replace("\n", "\r\n") };
            box.Select(0, 0); Theme.Scrollbars(box); w.Controls.Add(box);
            w.Show(this);
        }

        // ------------------------------------------------------------ new versions

        /// By itself this stays quiet about everything that goes wrong: being offline is not worth a message.
        async void CheckReleases(bool byHand)
        {
            if (asking) return;
            asking = true; asked = DateTime.UtcNow;
            if (byHand) state.Text = "Looking for new versions...";
            string error = null;
            try
            {
                latest = await Task.Run((Func<Release>)Release.Latest) ?? latest;
                var own = latest == null ? null : latest.App;
                if (own != null && Release.Newer(latest.Version, Self.Version) && Self.Waiting() != latest.Version && (byHand || store.Refused != latest.Version))
                    await Task.Run(() => Self.Prepare(Release.Get(own, p => { })));
            }
            catch (FrameException e) { error = e.Message; }
            asking = false;
            if (IsDisposed) return;
            Offers();
            if (!byHand) return;
            state.Text = "";
            if (error != null) Ui.Error(this, error);
            else if (latest == null) state.Text = "Nothing has been published yet.";
            else if (!updateSelf.Visible && !updateAll.Visible) state.Text = "Everything is up to date. The latest version is " + latest.Version + ".";
        }

        /// Shows the two update buttons only when there is something to do.
        void Offers()
        {
            var w = Self.Waiting();
            bool self = w != null && Release.Newer(w, Self.Version);
            if (self) updateSelf.Text = "Restart to update this app to " + w;
            updateSelf.Visible = self && !rolling;
            int n = latest == null || latest.Frames == null ? 0 : Release.Behind(frames.Values, latest.Version, new List<string>()).Count;
            if (n > 0) updateAll.Text = "Update " + (n == 1 ? "1 frame" : n + " frames") + " to " + latest.Version + "...";
            updateAll.Visible = n > 0 && !rolling;
        }

        void UpdateSelf()
        {
            var w = Self.Waiting();
            if (w == null) { Offers(); return; }
            Cursor = Cursors.WaitCursor;
            var bad = Self.Swap();
            Cursor = Cursors.Default;
            if (bad == null) { Close(); return; }
            store.Refused = w; store.Save(); Offers();
            Ui.Error(this, bad + "\n\nYou can also download it yourself:\ngithub.com/deliveredsolutions/PhotoFrameMatrix/releases");
        }

        async void UpdateAll()
        {
            if (rolling || latest == null || latest.Frames == null) return;
            var r = latest; var left = new List<string>();
            // In the order of the list, so it is clear which one goes first.
            var fs = Release.Behind(list.Items.Cast<ListViewItem>().Select(i => (Frame)i.Tag), r.Version, left);
            if (fs.Count == 0) { Offers(); return; }
            // A frame that is short of power is the worst one to begin with.
            fs = fs.OrderBy(f => f.LowPower).ToList();
            var low = fs.Where(f => f.LowPower).Select(f => f.Name).ToList();
            if (!Ui.Ask(this, "Update " + Names(fs) + " to version " + r.Version + "?\n\n\"" + fs[0].Name + "\" goes first. " + (fs.Count > 1 ? "The others follow one at a time, but only if that worked. " : "") +
                "It takes a few minutes per frame. Keep this app open and the frames switched on." +
                (low.Count > 0 ? "\n\nShort of power, which can make the update fail: " + string.Join(", ", low) + "." : "") +
                (left.Count > 0 ? "\n\nLeft out:\n" + string.Join("\n", left) : ""))) return;
            byte[] file;
            rolling = true; Offers();
            try
            {
                file = await Task.Run(() => Release.Get(r.Frames, p => { try { BeginInvoke((Action)(() => state.Text = "Downloading version " + r.Version + ": " + p + "%")); } catch (InvalidOperationException) { } }));
                if (UpdateFile.Version(file) != r.Version) throw new FrameException("The update file does not hold version " + r.Version + ".");
            }
            catch (FrameException e) { rolling = false; state.Text = ""; Offers(); Ui.Error(this, e.Message); return; }
            state.Text = "";
            await Install(fs, file, r.Version, left);
        }

        async void InstallUpdate()
        {
            if (rolling) { Ui.Error(this, "An update is already running."); return; }
            var fs = Selected(); byte[] file; string version;
            using (var o = new OpenFileDialog { Filter = "Photo frame update (*.pfu)|*.pfu", Title = "Choose the update file" })
            {
                if (o.ShowDialog(this) != DialogResult.OK) return;
                try { file = File.ReadAllBytes(o.FileName); version = UpdateFile.Version(file); }
                catch (Exception e) when (e is FrameException || e is IOException || e is UnauthorizedAccessException || e is ArgumentException) { Ui.Error(this, e.Message); return; }
            }
            if (!Ui.Ask(this, "Install version " + version + " on " + Names(fs) + "?\n\nThe frames are updated one after the other, a few minutes each. If one fails, it returns to its old version and the rest are left alone.")) return;
            rolling = true; Offers();
            await Install(fs, file, version, new List<string>());
        }

        /// One after the other; the first failure ends it.
        async Task Install(List<Frame> fs, byte[] file, string version, List<string> left)
        {
            var k = key; int done = 0; string bad = null;
            foreach (var f in fs) f.Busy = "Waiting for its turn";
            Redraw();
            foreach (var f in fs)
            {
                try
                {
                    await Task.Run(() => f.Install(k, file, s => { f.Busy = s; try { BeginInvoke((Action)Redraw); } catch (InvalidOperationException) { } }));
                    f.Busy = null; done++; Redraw();
                }
                catch (FrameException e) { bad = f.Name + ": " + e.Message + (done + 1 < fs.Count ? "\n\nThe remaining frames were not changed." : ""); break; }
            }
            foreach (var x in fs) x.Busy = null;
            rolling = false; Redraw();
            if (bad != null) { Ui.Error(this, bad); return; }
            state.Text = "Version " + version + " installed on " + Names(fs) + "." + (left.Count > 0 ? " Left out: " + string.Join("; ", left) + "." : "");
        }
    }

    static class Program
    {
        [STAThread]
        static void Main(string[] a)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            // A version downloaded last time takes over now, unless Windows has refused it before.
            var w = a.Contains("--updated") ? null : Self.Waiting();
            if (w != null && Release.Newer(w, Self.Version))
            {
                var store = Store.Load();
                if (store.Refused != w)
                {
                    if (Self.Swap() == null) return;
                    store.Refused = w; store.Save();
                }
            }
            var m = new MainForm();
            // Not at once: the version that started this one still watches for a few seconds, and needs the old file if it fails.
            var settled = new Timer { Interval = 15000 };
            settled.Tick += (s, e) => { settled.Stop(); Self.Settled(); };
            m.Shown += (s, e) => settled.Start();
            Application.Run(m);
        }
    }
}
