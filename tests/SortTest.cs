// The frame list in the real main window: orders by every column and keeps the selection. Needs a display.
using System; using System.Collections.Generic; using System.Linq; using System.Reflection; using System.Windows.Forms; using PhotoFrameManager;
static class SortTest {
  const BindingFlags F = BindingFlags.NonPublic | BindingFlags.Instance;
  static int bad;
  static void Is(string what, string got, string want) { Console.WriteLine((got == want ? "PASS " : "FAIL ") + what + ": " + got); if (got != want) bad++; }
  [STAThread] static int Main(string[] a) {
    var m = new MainForm(); Func<string, object> g = n => typeof(MainForm).GetField(n, F).GetValue(m);
    Release.Api = "http://127.0.0.1:1/"; ((Store)g("store")).FleetPassword = "abcdefgh"; m.Show(); Application.DoEvents(); ((Timer)g("timer")).Stop();
    var fr = (Dictionary<string, Frame>)g("frames"); var list = (ListView)g("list"); fr.Clear(); list.Items.Clear();
    Action<string, string, string, string, object> add = (id, name, ip, ver, photos) => fr[id] = new Frame { Id = id, Name = name, Ip = ip, Port = 1, Version = ver, KeyOk = true, Orientation = id == "c" ? "portrait" : "landscape",
      Note = photos == null ? "off" : "", Status = photos == null ? null : new Dictionary<string, object> { { "photos", photos }, { "nas_online", id != "b" }, { "showing", id + ".jpg" }, { "sync", "ok" } } };
    add("a", "Frame 10", "10.10.40.9", "1.0.10", 250); add("b", "Frame 2", "10.10.40.101", "1.0.9", 1000); add("c", "frame 1", "10.10.40.20", "1.0.1", 30); add("d", "Attic", "10.10.40.100", "", null);
    Action redraw = () => typeof(MainForm).GetMethod("Redraw", F).Invoke(m, null);
    Func<string> now = () => string.Join("", list.Items.Cast<ListViewItem>().Select(i => ((Frame)i.Tag).Id));
    Action<int> click = c => { typeof(ListView).GetMethod("OnColumnClick", F).Invoke(list, new object[] { new ColumnClickEventArgs(c) }); Application.DoEvents(); };
    ((RowOrder)g("order")).Column = 0; ((RowOrder)g("order")).Descending = false; redraw();
    Is("name", now(), "dcba"); list.Items[1].Selected = true;
    click(0); Is("name reversed", now(), "abcd"); Is("still selected", string.Join("", list.SelectedItems.Cast<ListViewItem>().Select(i => ((Frame)i.Tag).Id)), "c");
    click(1); Is("address", now(), "acdb"); click(2); Is("version, blank last", now(), "cbad"); click(3); Is("photos", now(), "cabd"); click(3); Is("photos reversed, blank last", now(), "bacd");
    fr["c"].Status["photos"] = 5000; redraw(); Is("moves when its value changes", now(), "cbad"); Is("arrow", list.Columns[3].Text + "|" + list.Columns[0].Text, "Photos \u25BC|Name");
    Is("no columns for orientation and NAS", string.Join(",", list.Columns.Cast<ColumnHeader>().Select(c => (string)c.Tag)), "Name,Address,Version,Photos,Now showing,Status,Power"); Is("power is shown before the file name", list.Columns[6].DisplayIndex + "," + list.Columns[4].DisplayIndex + "," + list.Columns[5].DisplayIndex, "4,5,6"); Is("orientation is in words too", list.Items.Cast<ListViewItem>().First(i => i.Tag == fr["c"]).ToolTipText, "portrait");
    Func<string> nas = () => { var t = Frame.NasOf(new[] { fr["a"], fr["b"], fr["c"] }); return t.Item1 + ": " + t.Item2; };
    fr["b"].Status["sync"] = "NAS 10.10.1.254 is offline"; Is("some reach the NAS", nas(), "2 of 3: Not reached by Frame 2");
    fr["b"].Status["sync"] = "NAS refused the username or password"; Is("NAS refuses one", nas(), "Problem: See Frame 2"); fr["b"].Status["sync"] = "NAS 10.10.1.254 is offline";
    fr["a"].Status["nas_online"] = fr["c"].Status["nas_online"] = false; fr["a"].Status["sync"] = fr["c"].Status["sync"] = "the NAS stopped responding"; Is("NAS off", nas(), "Offline: Photos come from the SD cards");
    foreach (var x in "abc") { fr[x + ""].Status["nas_online"] = true; fr[x + ""].Status["sync"] = "ok"; } Is("NAS on", nas(), "Online: All frames reach it"); foreach (var x in "abc") fr[x + ""].Status["nas_online"] = null; Is("not known", nas(), "-: Not checked yet"); foreach (var x in "abc") fr[x + ""].Status["nas_online"] = x != 'b'; redraw();
    click(5); Is("status, worst first", now().Substring(0, 2), "db");
    Func<string, string> health = id => fr[id].Health + ": " + fr[id].StatusText();
    var a1 = fr["a"].Status; Is("healthy", health("a"), "Healthy: Ok"); Is("switched off", health("d"), "Unreachable: Not reachable (switched off?)");
    a1["nas_online"] = false; a1["sync"] = "NAS 10.10.1.254 is offline"; Is("NAS off is normal", health("a"), "Healthy: OK");
    a1["sync"] = "NAS refused the username or password"; Is("NAS login refused", health("a"), "Unhealthy: NAS refused the username or password");
    a1["nas_online"] = true; a1["sync"] = "5 photos"; a1["panel_problem"] = "The panel does not answer"; Is("panel", health("a"), "Unhealthy: The panel does not answer. 5 photos");
    a1["panel_problem"] = ""; a1["temperature"] = 84.2; Is("hot", health("a"), "Unhealthy: Too hot: 84 °C. 5 photos"); a1["temperature"] = 55.0;
    a1["photos"] = 0; Is("no photos", health("a"), "Unhealthy: No photos yet. 5 photos"); a1["photos"] = 250;
    fr["a"].Busy = "Restarting"; Is("updating", health("a"), "Unhealthy: Restarting"); fr["a"].Busy = null;
    fr["a"].KeyOk = false; Is("password", health("a"), "Unhealthy: Uses a different fleet password"); fr["a"].KeyOk = true;
    fr["b"].Status["panel_problem"] = "The panel does not answer. Check its power and the DSI ribbon cable"; fr["b"].Status["sync"] = "57 photos, 0 new"; a1["sync"] = "250 photos, 0 new"; fr["c"].Status["sync"] = "NAS 10.10.1.254 is offline"; redraw();
    foreach (var p in new[] { "a:0", "b:3:60", "c:1:0" }) { var x = p.Split(':'); fr[x[0]].Status["power_dips"] = int.Parse(x[1]); fr[x[0]].Status["power_last_secs"] = x.Length > 2 ? (object)int.Parse(x[2]) : null; } redraw();
    Is("power, short", string.Join(",", "abcd".Select(x => list.Items.Cast<ListViewItem>().First(i => i.Tag == fr[x + ""]).SubItems[6].Text)), "OK,3 dips,Low now,");
    Is("power, long", fr["a"].Supply(false) + "; " + fr["b"].Supply(false) + "; " + fr["c"].Supply(false), "Fine, never below 4.63 V; Too low 3 times, last 1 min ago; Too low now, below 4.63 V");
    Is("names below the bars", string.Join(",", Bars.Short(new List<string> { "Frame 1", "Frame 10" })) + "|" + string.Join(",", Bars.Short(new List<string> { "Frame 1", "Hall" })) + "|" + string.Join(",", Bars.Short(new List<string> { "Frame 1" })), "1,10|Frame 1,Hall|Frame 1");
    click(4);
    Is("remembered", Store.Load().SortColumn + "", "4");
    if (a.Length > 0) { click(3); System.Threading.Thread.Sleep(300); Application.DoEvents(); try { System.Diagnostics.Process.Start("import", "-window root " + a[0]).WaitForExit(); } catch (System.ComponentModel.Win32Exception) { Console.WriteLine("(no picture: ImageMagick is not installed)"); } }
    Environment.Exit(bad); return bad; } }
