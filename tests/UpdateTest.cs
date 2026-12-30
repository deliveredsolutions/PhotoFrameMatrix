// New versions: finding, downloading, replacing the app's own file, and which frames are updated. GitHub is a small local server.
using System; using System.Collections.Generic; using System.Diagnostics; using System.IO; using System.Linq; using System.Net; using System.Reflection; using System.Text; using System.Threading; using System.Windows.Forms; using PhotoFrameManager;
using Json = System.Collections.Generic.Dictionary<string, object>;
static class UpdateTest {
  static int bad; static void Is(string w, bool ok, object x = null) { Console.WriteLine((ok ? "PASS " : "FAIL ") + w + (x == null ? "" : ": " + x)); if (!ok) bad++; }
  static string Fails(Action a) { try { a(); return "no error"; } catch (FrameException e) { return e.Message; } }
  static readonly Dictionary<string, byte[]> web = new Dictionary<string, byte[]>();
  static byte[] Pfu(string v) { var h = Encoding.UTF8.GetBytes("{\"version\":\"" + v + "\"}"); return Encoding.ASCII.GetBytes("PFUPDATE").Concat(new byte[] { 0, 0, 0, (byte)h.Length }).Concat(h).Concat(new byte[300000]).ToArray(); }
  static string Asset(string n, byte[] b, string url = null, string sum = null, int more = 0) { return "{\"name\":\"" + n + "\",\"size\":" + (b.Length + more) + ",\"digest\":" + (sum ?? "\"sha256:" + Release.Sum(b) + "\"") + ",\"browser_download_url\":\"" + (url ?? Release.Files + "v1.3.0/" + n) + "\"}"; }
  static string Rel(string v, params string[] a) { return "{\"tag_name\":\"" + v + "\",\"draft\":false,\"prerelease\":false,\"assets\":[" + string.Join(",", a) + "]}"; }
  [STAThread] static int Main(string[] a) {
    foreach (var t in new[] { "1.3.0>1.2.9", "1.10.0>1.9.2", "2.0.0>1.99.99", "1.3.0>1.3.0-beta", "v1.3.0>1.2.0", "0.0.1>dev" }) { var p = t.Split('>'); Is(t, Release.Newer(p[0], p[1]) && !Release.Newer(p[1], p[0])); }
    Is("same version", !Release.Newer("1.3.0", "1.3.0") && !Release.Newer("v1.3.0", "1.3"));

    int port = 20000 + Process.GetCurrentProcess().Id % 20000; var root = "http://127.0.0.1:" + port + "/";
    Release.Api = root + "latest"; Release.Files = root + "dl/";
    Is("no server", Fails(() => Release.Latest()).StartsWith("GitHub could not be asked"));
    var l = new HttpListener(); l.Prefixes.Add(root); l.Start();
    new Thread(() => { while (true) { var c = l.GetContext(); byte[] b; if (c.Request.UserAgent == "" || !web.TryGetValue(c.Request.Url.AbsolutePath, out b)) { c.Response.StatusCode = 404; b = new byte[0]; } c.Response.OutputStream.Write(b, 0, b.Length); c.Response.Close(); } }) { IsBackground = true }.Start();
    Is("nothing published", Release.Latest() == null);
    byte[] exe = File.ReadAllBytes(Assembly.GetExecutingAssembly().Location), pfu = Pfu("1.3.0");
    Action<string> publish = s => web["/latest"] = Encoding.UTF8.GetBytes(s);
    publish(Rel("v1.3.0", Asset("PhotoFrameManager.exe", exe), Asset("photoframe-1.3.0.pfu", pfu), Asset("photoframe-1.3.0.img.xz", exe)));
    web["/dl/v1.3.0/PhotoFrameManager.exe"] = exe; web["/dl/v1.3.0/photoframe-1.3.0.pfu"] = pfu;
    var r = Release.Latest(); int last = 0;
    Is("release is read", r.Version == "1.3.0" && r.App.Size == exe.Length && r.Frames.Name == "photoframe-1.3.0.pfu");
    Is("download", Release.Get(r.Frames, p => last = p).SequenceEqual(pfu) && last == 100);
    web["/dl/v1.3.0/photoframe-1.3.0.pfu"] = pfu.Take(1000).ToArray(); Is("cut short", Fails(() => Release.Get(r.Frames, p => { })).Contains("incomplete"));
    web["/dl/v1.3.0/photoframe-1.3.0.pfu"] = pfu.Concat(new byte[1]).ToArray(); Is("too long", Fails(() => Release.Get(r.Frames, p => { })).Contains("incomplete"));
    var x = (byte[])pfu.Clone(); x[5000] ^= 1; web["/dl/v1.3.0/photoframe-1.3.0.pfu"] = x; Is("one bit wrong", Fails(() => Release.Get(r.Frames, p => { })).Contains("damaged"));
    web.Remove("/dl/v1.3.0/photoframe-1.3.0.pfu"); Is("file gone", Fails(() => Release.Get(r.Frames, p => { })).Contains("failed"));
    web["/dl/v1.3.0/photoframe-1.3.0.pfu"] = pfu;
    Is("no checksum, or another place: not offered", Release.Read(Rel("v1.3.0", Asset("PhotoFrameManager.exe", exe, null, "null"), Asset("photoframe-1.3.0.pfu", pfu, "https://example.com/dl/photoframe-1.3.0.pfu"))).Downloads.Count == 0);
    Is("test version and draft are ignored", Release.Read("{\"tag_name\":\"v9.0.0\",\"prerelease\":true}") == null && Release.Read("{\"tag_name\":\"v9.0.0\",\"draft\":true}") == null);
    foreach (var s in new[] { "", "[]", "<html>", "{}" }) Is("nonsense", Fails(() => Release.Read(s)).Contains("understood"));

    // Replacing itself. The "new version" is this test program; what matters is which file ends up where.
    var dir = Path.Combine(Path.GetTempPath(), "pfself" + port); Directory.CreateDirectory(dir); Self.Path = Path.Combine(dir, "PhotoFrameManager.exe");
    Func<string> files = () => string.Join(" ", Directory.GetFiles(dir).Select(f => Path.GetFileName(f).Replace("PhotoFrameManager", "") + "=" + (new FileInfo(f).Length == 3 ? "old" : "new")).OrderBy(f => f));
    Func<string, string, Func<ProcessStartInfo, Process>> run = (c, p) => i => { if (i.Arguments != "--updated" || i.FileName != Self.Path) throw new Exception("wrong start"); return Process.Start(new ProcessStartInfo(c, p) { UseShellExecute = false }); };
    Action begin = () => { foreach (var f in Directory.GetFiles(dir)) File.Delete(f); File.WriteAllText(Self.Path, "old"); Self.Prepare(exe); };
    begin(); Is("waits for the next start", files() == ".exe.new=new .exe=old" && Self.Waiting() == Assembly.GetExecutingAssembly().GetName().Version.ToString(3), files());
    var sleeper = Self.Swap(run("sleep", "8")); Is("new version runs", sleeper == null && files() == ".exe.old=old .exe=new", files());
    Self.Settled(); Is("old one is removed later", files() == ".exe=new", files());
    begin(); var m = Self.Swap(run("true", "")); Is("ends at once: old version is back", m != null && m.Contains("stays in use") && files() == ".exe=old", files());
    begin(); m = Self.Swap(i => { throw new System.ComponentModel.Win32Exception(4551, "An Application Control policy has blocked this file"); }); Is("blocked by Windows: old version is back", m.Contains("Application Control") && files() == ".exe=old", files());
    File.WriteAllText(Self.Path + ".new", "junk"); Is("junk is not started", Self.Waiting() == null && files() == ".exe=old", files());
    File.Delete(Self.Path); Self.Path = Path.Combine(dir, "missing", "x.exe"); Is("folder cannot be written", Fails(() => Self.Prepare(exe)).Contains("could not be saved")); Directory.Delete(dir, true); Self.Path = Assembly.GetExecutingAssembly().Location;

    // Which frames, and the buttons.
    Func<string, string, string, Frame> fr = (n, v, more) => new Frame { Id = n, Name = n, Ip = "127.0.0.1", KeyOk = true, Version = v, Status = (Json)Util.FromJson("{\"photos\":5,\"sync\":\"x\"" + more + "}") };
    var low = fr("Low", "1.2.0", ",\"power_dips\":3,\"power_last_secs\":60"); var off = fr("Off", "1.2.0", ""); off.Note = "off"; var key = fr("Key", "1.2.0", ""); key.KeyOk = false;
    var all = new[] { low, fr("A", "1.1.0", ""), fr("Same", "1.3.0", ""), fr("Ahead", "1.4.0", ""), off, key, fr("Old", "1.2.0", ",\"update_blocked\":\"bootloader\"") };
    var left = new List<string>(); var go = Release.Behind(all, "1.3.0", left);
    Is("only the ones that are behind", string.Join(",", go.Select(f => f.Name)) == "Low,A", string.Join(",", go.Select(f => f.Name)));
    Is("the others are explained", left.Count == 3 && left[0] == "Off: not reachable" && left[1].StartsWith("Key: ") && left[2] == "Old: bootloader", string.Join("; ", left));
    Is("low power is yellow", low.Health == Health.Unhealthy && low.StatusText().StartsWith("Low power: the supply voltage dropped 3 times"), low.StatusText());
    Is("one dip", fr("x", "1", ",\"power_dips\":1,\"power_last_secs\":60").StatusText().Contains("dropped once")); Is("yesterday's dip is forgotten", fr("x", "1", ",\"power_dips\":1,\"power_last_secs\":90000").Health == Health.Healthy);
    Is("older frames say nothing about power", fr("x", "1", "").Health == Health.Healthy && fr("x", "1", ",\"power_dips\":0,\"power_last_secs\":null").Health == Health.Healthy);
    Application.EnableVisualStyles(); var w = new MainForm(); Func<string, object> g = n => typeof(MainForm).GetField(n, BindingFlags.NonPublic | BindingFlags.Instance).GetValue(w);
    ((Store)g("store")).FleetPassword = "abcdefgh"; w.Show(); Application.DoEvents(); ((System.Windows.Forms.Timer)g("timer")).Stop();
    var d = (Dictionary<string, Frame>)g("frames"); foreach (var f in all) d[f.Id] = f;
    typeof(MainForm).GetField("latest", BindingFlags.NonPublic | BindingFlags.Instance).SetValue(w, r); Action draw = () => { typeof(MainForm).GetMethod("Redraw", BindingFlags.NonPublic | BindingFlags.Instance).Invoke(w, null); Application.DoEvents(); };
    draw(); var ub = (Button)g("updateAll"); Is("button", ub.Visible && ub.Text == "Update 2 frames to 1.3.0...", ub.Text);
    if (a.Length > 0) { w.Location = new System.Drawing.Point(0, 0); Thread.Sleep(300); Application.DoEvents(); try { Process.Start("import", "-window root " + a[0]).WaitForExit(); } catch (System.ComponentModel.Win32Exception) { Console.WriteLine("(no picture: ImageMagick is not installed)"); } }
    foreach (var f in all) f.Version = "1.3.0"; draw(); Is("no button when all are up to date", !ub.Visible);
    Console.WriteLine(bad == 0 ? "ALL PASSED" : bad + " FAILED"); Environment.Exit(bad); return bad; } }
