// Drives the manager's own network code against live frames, without the windows.
using System; using System.Linq; using System.Collections.Generic; using PhotoFrameManager;
static class Cli { static int Main(string[] a) {
  var key = Util.FleetKey(a[0]);
  if (a.Length == 4 && a[1] == "install") {
    var file = System.IO.File.ReadAllBytes(a[3]); Console.WriteLine("file version " + UpdateFile.Version(file));
    var fr = new Frame { Ip = "127.0.0.1", Port = int.Parse(a[2]) }; string last = "";
    try { Console.WriteLine("RESULT installed " + fr.Install(key, file, m => { if (m != last && !m.Contains("%")) Console.WriteLine("  " + m); last = m; })); }
    catch (FrameException e) { Console.WriteLine("RESULT " + e.Message); }
    return 0; }
  Console.WriteLine("key " + Util.Hex(key).Substring(0, 8) + "  /24 expands to " + Search.Expand("10.10.20.0/24").Count + ", /32 to " + Search.Expand("10.10.20.7").Count);
  foreach (var bad in new[] { "10.1", "10.0.0.0/8", "abc", "1.2.3.4/33" }) try { Search.Expand(bad); Console.WriteLine("accepted " + bad); } catch (FrameException e) { Console.WriteLine("refused: " + e.Message); }
  var fs = Search.Run(key, a.Length > 1 ? Search.Expand(a[1]) : new List<System.Net.IPAddress>());
  foreach (var f in fs.OrderBy(x => x.Name)) { f.Refresh(key); Console.WriteLine(f.Name + " " + f.Ip + " keyok=" + f.KeyOk + " photos=" + Util.Str(f.Status, "photos") + " peers=" + ((object[])f.Status["peers"]).Length); }
  if (fs.Count > 0) { var f = fs[0]; using (var c = f.Open(key)) { var r = (Dictionary<string, object>)c.Command("set_config", new Dictionary<string, object> { { "set", new Dictionary<string, object> { { "refresh_max", 55 } } } }); Console.WriteLine("refresh_max now " + r["refresh_max"]); }
    try { using (var c = f.Open(Util.FleetKey("wrong"))) c.Command("status"); Console.WriteLine("WRONG PASSWORD ACCEPTED"); } catch (FrameException e) { Console.WriteLine("wrong password: " + e.Message); } }
  return 0; } }
