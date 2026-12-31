// Gives live frames a new fleet password through the Windows app's own code; password.py starts the frames. Arguments: step, network.
using System; using System.Collections.Generic; using System.Linq; using System.Reflection; using System.Threading.Tasks; using System.Windows.Forms; using PhotoFrameManager;
static class PasswordTest {
  static int bad; static void Is(string w, bool ok, object x = null) { Console.WriteLine((ok ? "PASS " : "FAIL ") + w + " " + x); if (!ok) bad++; }
  const BindingFlags F = BindingFlags.NonPublic | BindingFlags.Instance; const string Old = "test fleet", New = "k4mw-9xqe-pt37-hvc2"; static string said = "";
  static void Until(Func<bool> f, int s) { var e = DateTime.UtcNow.AddSeconds(s); while (!f() && DateTime.UtcNow < e) { Application.DoEvents(); System.Threading.Thread.Sleep(20); } }
  /// Presses `button` in the message that appears next.
  static void Press(string button) { var t = new Timer { Interval = 100 }; t.Tick += (s, e) => { var m = Application.OpenForms.OfType<MessageForm>().FirstOrDefault(); if (m == null) return; t.Stop(); said = string.Join("|", All(m).Select(c => c.Text)); ((Button)All(m).First(c => c is Button && c.Text == button)).PerformClick(); }; t.Start(); }
  static IEnumerable<Control> All(Control c) { return c.Controls.Cast<Control>().SelectMany(x => new[] { x }.Concat(All(x))); }
  [STAThread] static int Main(string[] a) {
    Is("strong", new[] { New, Util.NewPassword(), "correct horse battery staple" }.All(Util.Strong)); Is("weak", !new[] { "photoframes", "Summer2026!", "aaaa-aaaa-aaaa-aaaa", "11111111111111111111111", "" }.Any(Util.Strong));
    Release.Api = "http://127.0.0.1:1/"; var second = a[0] == "second"; var st = Store.Load(); if (!second) { st.FleetPassword = Old; st.Networks = a[1]; st.Save(); }
    else Is("both passwords are remembered", st.FleetPassword == New && st.OldPassword == Old);
    var m = new MainForm(); m.Show(); Func<string, object> g = n => typeof(MainForm).GetField(n, F).GetValue(m); var fr = (Dictionary<string, Frame>)g("frames"); var store = (Store)g("store");
    if (!second) {
      Until(() => fr.Values.Count(f => f.KeyOk && f.Status != null) == 10, 40); Is("ten frames", fr.Values.Count(f => f.KeyOk) == 10);
      Console.WriteLine("KILL"); Console.Out.Flush(); Console.ReadLine();
      store.OldPassword = Old; store.FleetPassword = New; store.Save(); typeof(MainForm).GetField("key", F).SetValue(m, Util.FleetKey(New));
      Press("OK"); var t = (Task)typeof(MainForm).GetMethod("GivePassword", F).Invoke(m, new object[] { fr.Values.Where(f => f.KeyOk).ToList(), Old }); Until(() => t.IsCompleted, 60);
      Is("the one that is off is named", said.Contains("still have the previous password") && said.Contains("Snug: "), said); Is("the others have it", fr.Values.Count(f => f.KeyOk) == 9);
      var one = fr.Values.First(f => f.Name == "Hall"); one.Refresh(Util.FleetKey(New)); try { one.Refresh(Util.FleetKey(Old)); Is("the old one is refused", false); } catch (FrameException) { Is("the old one is refused", true); }
      Is("asking twice does no harm", one.Rekey(Util.FleetKey(Old), Util.FleetKey(New)) == null); Is("the old one is kept for the rest", Store.Load().OldPassword == Old);
    } else {
      Until(() => fr.Count == 10 && fr.Values.Count(f => f.KeyOk && f.Status != null) == 9, 40); Is("nine with the new one, one behind", fr.Values.Count(f => f.KeyOk) == 9 && fr.Values.Single(f => !f.KeyOk).Name == "Snug");
      Press("OK"); typeof(MainForm).GetMethod("ChangePassword", F).Invoke(m, null); Until(() => fr.Values.All(f => f.KeyOk) && store.OldPassword == "", 60);
      Is("asked and given to the last one", said.Contains("not reached every frame yet: Snug"), said); Is("all ten", fr.Values.Count(f => f.KeyOk) == 10); Is("nothing left over", Store.Load().OldPassword == "" && Store.Load().FleetPassword == New); }
    Console.WriteLine(bad == 0 ? "ALL PASSED" : bad + " FAILED"); Console.Out.Flush(); Environment.Exit(bad); return bad; } }
