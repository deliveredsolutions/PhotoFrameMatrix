// The settings form with frames that know the caption setting, and with an older one. Needs a display.
using System; using System.Collections.Generic; using System.Linq; using System.Reflection; using System.Windows.Forms; using PhotoFrameManager;
using Json = System.Collections.Generic.Dictionary<string, object>;
static class SettingsTest {
  static int bad; static void Is(string w, bool ok) { Console.WriteLine((ok ? "PASS " : "FAIL ") + w); if (!ok) bad++; }
  static Json Cfg(string caption) { var c = new Json { { "name", "Hall" }, { "orientation", "landscape" }, { "flip", false }, { "panel", "10_1_inch" }, { "fit", "auto" }, { "refresh_min", 20 }, { "refresh_max", 40 }, { "sync_minutes", 15 },
      { "nas", new Json { { "path", @"\\n\s" }, { "username", "u" } } }, { "wifi", new Json { { "ssid", "w" } } } }; if (caption != null) c["caption"] = caption; return c; }
  static SettingsForm Open(params Json[] c) { var f = new SettingsForm(c.Select((x, i) => new Frame { Id = "f" + i, Name = "F" + i }).ToList(), c.ToList()); f.Show(); Application.DoEvents(); return f; }
  static Fields Of(SettingsForm f) { return (Fields)typeof(SettingsForm).GetField("f", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(f); }
  static bool Has(Fields f) { try { return f["caption"] != null; } catch (KeyNotFoundException) { return false; } }
  [STAThread] static int Main(string[] a) {
    var one = Open(Cfg("both")); var f = Of(one); Is("caption is offered and set", f.Get("caption") == "both" && f.Collect(true).Count == 0);
    f.Set("caption", "both"); ((ComboBox)f["caption"]).SelectedIndex = 3; var j = f.Collect(true); Is("only the change is sent", j.Count == 1 && (string)j["caption"] == "off");
    if (a.Length > 0) { using (var b = new System.Drawing.Bitmap(one.Width, one.Height)) { one.DrawToBitmap(b, new System.Drawing.Rectangle(0, 0, b.Width, b.Height)); b.Save(a[0]); } }
    Is("frames that differ", Of(Open(Cfg("both"), Cfg("date"))).Get("caption") == null);
    Is("not offered when a frame is older", !Has(Of(Open(Cfg("both"), Cfg(null)))) && !Has(Of(Open(Cfg(null)))));
    Console.WriteLine(bad == 0 ? "ALL PASSED" : bad + " FAILED"); return bad; } }
