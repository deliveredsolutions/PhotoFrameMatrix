// Talking to the frames: search, encrypted connection, settings storage. No user interface here.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using System.Security.Cryptography;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;

namespace PhotoFrameManager
{
    using Json = Dictionary<string, object>;

    public class FrameException : Exception { public FrameException(string m) : base(m) { } }

    public static class Util
    {
        public static string Ago(double secs) { return secs < 5400 ? Math.Max(1, Math.Round(secs / 60)) + " min" : secs < 172800 ? Math.Round(secs / 3600) + " hours" : Math.Round(secs / 86400) + " days"; }

        static JavaScriptSerializer Ser() { return new JavaScriptSerializer { MaxJsonLength = 16 << 20 }; }
        public static string ToJson(object o) { return Ser().Serialize(o); }
        public static object FromJson(string s) { return Ser().DeserializeObject(s); }
        public static string Hex(byte[] b) { return string.Concat(b.Select(x => x.ToString("x2"))); }

        /// The key every frame of this fleet carries. Slow on purpose, to make guessing expensive.
        public static byte[] FleetKey(string password)
        {
            using (var k = new Rfc2898DeriveBytes(Encoding.UTF8.GetBytes(password), Encoding.ASCII.GetBytes("photo-frame-fleet-v1"),
                                                  200000, HashAlgorithmName.SHA256))
                return k.GetBytes(32);
        }

        /// A password nobody can guess, such as k4mw-9xqe-pt37-hvc2.
        public static string NewPassword()
        {
            const string abc = "abcdefghjkmnpqrstuvwxyz23456789";
            // 256 is not a multiple of 31; skip the uneven rest.
            var c = Random(200).Where(b => b < 248).Take(16).Select(b => abc[b % 31]).ToArray();
            return string.Join("-", Enumerable.Range(0, 4).Select(i => new string(c, i * 4, 4)));
        }
        /// What the frames say to each other lets anybody on their network try out passwords at home, millions a day. So only one
        /// made by the app, or something really long, is safe.
        public static bool Strong(string p)
        {
            return System.Text.RegularExpressions.Regex.IsMatch(p, "^([a-z2-9]{4}-){3}[a-z2-9]{4}$") && p.Distinct().Count() >= 7 || p.Length >= 20 && p.Distinct().Count() >= 10;
        }

        public static byte[] Hmac(byte[] key, params byte[][] parts)
        {
            using (var h = new HMACSHA256(key)) return h.ComputeHash(parts.SelectMany(p => p).ToArray());
        }

        public static byte[] Random(int n)
        {
            var b = new byte[n];
            using (var r = RandomNumberGenerator.Create()) r.GetBytes(b);
            return b;
        }

        public static string Str(Json j, string k)
        {
            object v;
            return j != null && j.TryGetValue(k, out v) && v != null ? Convert.ToString(v, System.Globalization.CultureInfo.InvariantCulture) : "";
        }
        public static bool Bool(Json j, string k) { return Str(j, k) == "True"; }
        public static Json Obj(Json j, string k)
        {
            object v;
            return j != null && j.TryGetValue(k, out v) ? v as Json ?? new Json() : new Json();
        }
    }

    /// One encrypted connection to a frame. The counterpart is mgmt.rs.
    public class Connection : IDisposable
    {
        readonly TcpClient tcp = new TcpClient { NoDelay = true };
        readonly NetworkStream net;
        readonly byte[] txEnc, txMac, rxEnc, rxMac;
        ulong txSeq, rxSeq;
        bool proven;

        public Connection(string ip, int port, byte[] key, int timeoutMs = 5000)
        {
            try
            {
                if (!tcp.ConnectAsync(ip, port).Wait(timeoutMs)) throw new FrameException("No answer from " + ip);
            }
            catch (AggregateException e) { tcp.Close(); throw new FrameException("Cannot reach " + ip + ": " + e.GetBaseException().Message); }
            catch (FrameException) { tcp.Close(); throw; }
            net = tcp.GetStream();
            net.ReadTimeout = net.WriteTimeout = 20000;
            var hello = Read(20);
            if (Encoding.ASCII.GetString(hello, 0, 4) != "PFM1") throw new FrameException(ip + " is not a photo frame");
            byte[] sn = hello.Skip(4).ToArray(), cn = Util.Random(16);
            net.Write(cn, 0, 16);
            Func<string, byte[]> k = l => Util.Hmac(key, Encoding.ASCII.GetBytes(l), sn, cn);
            txEnc = k("c2s enc"); txMac = k("c2s mac"); rxEnc = k("s2c enc"); rxMac = k("s2c mac");
        }

        public int ReadTimeout { set { net.ReadTimeout = value; } }

        byte[] Read(int n)
        {
            var b = new byte[n];
            for (int got = 0; got < n;)
            {
                int r;
                try { r = net.Read(b, got, n - got); }
                catch (IOException) { r = 0; }
                if (r == 0) throw new FrameException(proven || txMac == null ? "The connection was lost" : "The frame refused the fleet password");
                got += r;
            }
            return b;
        }

        static byte[] BigEndian(ulong v, int n)
        {
            var b = new byte[n];
            for (int i = n - 1; i >= 0; i--, v >>= 8) b[i] = (byte)v;
            return b;
        }

        static Aes NewAes(byte[] key, byte[] iv)
        {
            var a = Aes.Create();
            a.KeySize = 256; a.Mode = CipherMode.CBC; a.Padding = PaddingMode.PKCS7; a.Key = key; a.IV = iv;
            return a;
        }

        void Send(byte kind, byte[] data, int off, int len)
        {
            var plain = new byte[len + 1];
            plain[0] = kind;
            Buffer.BlockCopy(data, off, plain, 1, len);
            byte[] iv = Util.Random(16), ct;
            using (var a = NewAes(txEnc, iv)) using (var e = a.CreateEncryptor()) ct = e.TransformFinalBlock(plain, 0, plain.Length);
            var tag = Util.Hmac(txMac, BigEndian(txSeq++, 8), iv, ct);
            var rec = BigEndian((ulong)(48 + ct.Length), 4).Concat(iv).Concat(ct).Concat(tag).ToArray();
            try { net.Write(rec, 0, rec.Length); }
            catch (IOException) { throw new FrameException("The connection was lost"); }
        }

        Json Receive()
        {
            var l = Read(4);
            int n = l[0] << 24 | l[1] << 16 | l[2] << 8 | l[3];
            if (n < 64 || n > 16 << 20) throw new FrameException("Damaged answer from the frame");
            var rec = Read(n);
            var iv = rec.Take(16).ToArray();
            var ct = rec.Skip(16).Take(n - 48).ToArray();
            var tag = Util.Hmac(rxMac, BigEndian(rxSeq++, 8), iv, ct);
            int diff = 0;
            for (int i = 0; i < 32; i++) diff |= tag[i] ^ rec[n - 32 + i];
            if (diff != 0) throw new FrameException("The frame uses a different fleet password");
            proven = true;
            byte[] p;
            using (var a = NewAes(rxEnc, iv)) using (var d = a.CreateDecryptor()) p = d.TransformFinalBlock(ct, 0, ct.Length);
            var r = (Json)Util.FromJson(Encoding.UTF8.GetString(p, 1, p.Length - 1));
            if (r.ContainsKey("error")) throw new FrameException(Util.Str(r, "error"));
            return r;
        }

        public object Command(string cmd, Json args = null)
        {
            var q = args == null ? new Json() : new Json(args);
            q["cmd"] = cmd;
            var b = Encoding.UTF8.GetBytes(Util.ToJson(q));
            Send(0, b, 0, b.Length);
            object v;
            return Receive().TryGetValue("ok", out v) ? v : null;
        }

        /// Returns the version now waiting for its first start.
        public string Update(byte[] file, Action<int> percent)
        {
            Command("update", new Json { { "size", file.Length } });
            const int Chunk = 256 << 10;
            for (int at = 0; at < file.Length; at += Chunk)
            {
                Send(1, file, at, Math.Min(Chunk, file.Length - at));
                Receive();
                percent((int)(Math.Min(at + Chunk, file.Length) * 100L / file.Length));
            }
            ReadTimeout = 240000; // writing and checking the SD card
            return Util.Str(Receive(), "ok");
        }

        public void Dispose() { tcp.Close(); }
    }

    /// The order is also the sorting order: what needs attention comes first.
    public enum Health { Unreachable, Unhealthy, Healthy, Unknown }

    public class Frame
    {
        public string Id, Name, Ip, Version = "", Orientation = "", Note = "";
        public int Port;
        public bool KeyOk;
        public DateTime Seen;
        /// What this app is doing with the frame right now, e.g. installing an update.
        public string Busy;
        public Json Status;
        public Health Drawn = Health.Unknown;

        int misses;

        /// One lost answer on Wi-Fi is no news; two in a row are.
        public void Poll(byte[] key)
        {
            try { Refresh(key); misses = 0; }
            catch (FrameException e) { if (++misses > 1 || Status == null) Note = e.Message; }
        }

        /// A NAS that is switched off is normal: the frame carries on with its own copies.
        static bool NasJustOff(string sync)
        {
            return sync.EndsWith("is offline") || sync.StartsWith("connection to the NAS lost") || sync == "the NAS stopped responding" || sync == "Waiting for the network";
        }

        /// Whether this frame reaches the NAS; null while it has not tried yet.
        public bool? Nas { get { var s = Util.Str(Status, "nas_online"); return s == "" ? (bool?)null : s == "True"; } }

        /// The NAS as all reachable frames see it: in a word, in a sentence, and the share of frames that reach it (-1: not known).
        public static Tuple<string, string, double> NasOf(IEnumerable<Frame> frames)
        {
            var known = frames.Where(f => f.Nas != null).ToList(); int up = known.Count(f => f.Nas == true);
            if (known.Count == 0) return Tuple.Create("-", "Not checked yet", -1.0);
            var refused = known.Where(f => f.Nas == false && !NasJustOff(Util.Str(f.Status, "sync"))).ToList();
            var share = (double)up / known.Count;
            if (refused.Count > 0) return Tuple.Create("Problem", "See " + string.Join(", ", refused.Select(f => f.Name)), share);
            if (up == known.Count) return Tuple.Create("Online", known.Count == 1 ? "The frame reaches it" : "All frames reach it", share);
            if (up == 0) return Tuple.Create("Offline", "Photos come from the SD cards", share);
            return Tuple.Create(up + " of " + known.Count, "Not reached by " + string.Join(", ", known.Where(f => f.Nas == false).Select(f => f.Name)), share);
        }

        /// A dip within the last day. A frame restarted since then starts counting anew.
        /// The Pi cannot measure its supply voltage, only notice when it is below about 4.63 V. Empty if the frame does not say.
        public string Supply(bool brief)
        {
            double dips, ago;
            if (!double.TryParse(Util.Str(Status, "power_dips"), out dips)) return "";
            if (dips < 1) return brief ? "OK" : "Fine, never below 4.63 V";
            if (!double.TryParse(Util.Str(Status, "power_last_secs"), out ago)) ago = double.NaN;
            if (ago <= 3) return brief ? "Low now" : "Too low now, below 4.63 V";
            return brief ? dips + (dips == 1 ? " dip" : " dips") : "Too low " + (dips == 1 ? "once" : dips + " times") + (double.IsNaN(ago) ? "" : ", last " + Util.Ago(ago) + " ago");
        }

        public bool LowPower
        {
            get
            {
                double dips, ago;
                return double.TryParse(Util.Str(Status, "power_dips"), out dips) && dips > 0 && double.TryParse(Util.Str(Status, "power_last_secs"), out ago) && ago < 86400;
            }
        }

        /// Everything that needs attention, in words. Empty for a healthy frame.
        public List<string> Problems()
        {
            var p = new List<string>();
            if (Status == null) return p;
            var sync = Util.Str(Status, "sync");
            double photos, temp;
            double.TryParse(Util.Str(Status, "photos"), out photos);
            double.TryParse(Util.Str(Status, "temperature"), System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out temp);
            if (Util.Str(Status, "panel_problem") != "") p.Add(Util.Str(Status, "panel_problem"));
            if (Util.Bool(Status, "on_trial")) p.Add("Checking the new version");
            else if (Util.Str(Status, "update_blocked") != "") p.Add("No updates: " + Util.Str(Status, "update_blocked"));
            if (Util.Str(Status, "last_update").Contains("failed")) p.Add(Util.Str(Status, "last_update"));
            if (Util.Str(Status, "slot") == "rescue") p.Add("Running the rescue system");
            if (temp >= 80) p.Add("Too hot: " + temp.ToString("0") + " °C");
            if (sync.StartsWith("Display problem") || (Util.Str(Status, "nas_online") == "False" && !Util.Bool(Status, "syncing") && !NasJustOff(sync))) p.Add(sync);
            if (LowPower) p.Add("Low power: the supply voltage dropped " + (Util.Str(Status, "power_dips") == "1" ? "once" : Util.Str(Status, "power_dips") + " times") + ". Use a stronger power supply or a shorter cable");
            if (photos == 0) p.Add("No photos yet");
            return p;
        }

        public Health Health
        {
            get
            {
                if (Busy != null || !KeyOk) return Health.Unhealthy;
                if (Note != "") return Health.Unreachable;
                if (Status == null) return Health.Unknown;
                return Problems().Count > 0 ? Health.Unhealthy : Health.Healthy;
            }
        }

        public string StatusText()
        {
            if (Busy != null) return Busy;
            if (!KeyOk) return "Uses a different fleet password";
            if (Note != "") return "Not reachable (switched off?)";
            if (Status == null) return "";
            var s = Util.Str(Status, "sync");
            var p = Status.ContainsKey("sync_progress") ? Status["sync_progress"] as object[] : null;
            if (Util.Bool(Status, "syncing") && p != null && Convert.ToInt32(p[1]) > 0) s = "Copying photo " + (Convert.ToInt32(p[0]) + 1) + " of " + p[1];
            // Whether the NAS is on is the same for all frames and has a place of its own.
            if (NasJustOff(s)) s = "";
            var all = Problems();
            if (s != "" && !all.Contains(s)) all.Add(s);
            if (all.Count == 0) all.Add("OK");
            if (Util.Bool(Status, "paused")) all.Insert(0, "Paused by touch");
            return string.Join(". ", all.Select(x => char.ToUpper(x[0]) + x.Substring(1)));
        }

        public Connection Open(byte[] key) { return new Connection(Ip, Port, key); }

        /// Gives the frame a new fleet password. Null if it has it now, otherwise what went wrong.
        public string Rekey(byte[] from, byte[] to)
        {
            string bad;
            try { using (var c = Open(from)) c.Command("set_config", new Json { { "set", new Json { { "fleet_key", Util.Hex(to) } } } }); return null; }
            catch (FrameException e) { bad = e.Message; }
            // The answer may have been lost after the frame had already changed over.
            try { using (var c = Open(to)) c.Command("status"); return null; }
            catch (FrameException) { return bad; }
        }

        public void Refresh(byte[] key)
        {
            using (var c = Open(key)) Status = (Json)c.Command("status");
            Name = Util.Str(Status, "name"); Version = Util.Str(Status, "version"); Orientation = Util.Str(Status, "orientation");
            Seen = DateTime.UtcNow; Note = "";
        }

        /// Send an update and stay with the frame until it runs it - or has gone back.
        public string Install(byte[] key, byte[] file, Action<string> say)
        {
            string want;
            using (var c = Open(key))
                want = c.Update(file, p => say(p < 100 ? "Sending update " + p + "%" : "Writing and checking"));
            say("Restarting");
            var end = DateTime.UtcNow.AddMinutes(12);
            bool seenDown = false;
            while (DateTime.UtcNow < end)
            {
                Thread.Sleep(3000);
                try { Refresh(key); }
                catch (FrameException) { seenDown = true; continue; }
                double up;
                double.TryParse(Util.Str(Status, "uptime_secs"), out up);
                if (!seenDown && up > 60) continue; // still the old system, about to restart
                if (Util.Bool(Status, "on_trial")) { say("Checking the new version"); continue; }
                var last = Util.Str(Status, "last_update");
                if (Version == want && last.StartsWith("updated")) return want;
                if (last.Contains("failed")) throw new FrameException(char.ToUpper(last[0]) + last.Substring(1));
            }
            throw new FrameException("The frame did not come back after the update. Switch it off and on again: it then starts the previous version.");
        }
    }

    public static class Search
    {
        public const int FramePort = 47800;

        /// Accepts "10.10.20.0/24", "10.10.20.17" and several of them separated by commas or spaces.
        public static List<IPAddress> Expand(string text)
        {
            var r = new List<IPAddress>();
            foreach (var part in (text ?? "").Split(new[] { ',', ';', ' ' }, StringSplitOptions.RemoveEmptyEntries))
            {
                var s = part.Split('/');
                IPAddress ip; int bits = 32;
                if (!IPAddress.TryParse(s[0], out ip) || ip.AddressFamily != AddressFamily.InterNetwork || s[0].Count(c => c == '.') != 3
                    || s.Length > 2 || (s.Length == 2 && !int.TryParse(s[1], out bits)) || bits > 32)
                    throw new FrameException("\"" + part + "\" is not an address or a network like 10.10.20.0/24");
                if (bits < 20) throw new FrameException("\"" + part + "\" is too large to search; use /20 or smaller");
                var b = ip.GetAddressBytes();
                uint a = (uint)(b[0] << 24 | b[1] << 16 | b[2] << 8 | b[3]), size = 1u << (32 - bits);
                a &= ~(size - 1);
                for (uint i = 0; i < size; i++)
                    if (size <= 2 || (i != 0 && i != size - 1))
                        r.Add(new IPAddress(new[] { (byte)((a + i) >> 24), (byte)((a + i) >> 16), (byte)((a + i) >> 8), (byte)(a + i) }));
            }
            return r;
        }

        static IEnumerable<IPAddress> Broadcasts()
        {
            foreach (var n in NetworkInterface.GetAllNetworkInterfaces().Where(n => n.OperationalStatus != OperationalStatus.Down))
                foreach (var u in n.GetIPProperties().UnicastAddresses.Where(u => u.Address.AddressFamily == AddressFamily.InterNetwork && !IPAddress.IsLoopback(u.Address)))
                {
                    byte[] a = u.Address.GetAddressBytes(), m;
                    try { m = u.IPv4Mask.GetAddressBytes(); } catch (NotImplementedException) { continue; }
                    yield return new IPAddress(a.Select((x, i) => (byte)(x | ~m[i])).ToArray());
                }
        }

        /// Broadcasts reach frames on the PC's own network; other networks (VLANs) are asked address by address.
        public static List<Frame> Run(byte[] key, IEnumerable<IPAddress> others, int port = FramePort)
        {
            var found = new Dictionary<string, Frame>();
            var probe = Encoding.ASCII.GetBytes("{\"t\":\"probe\"}");
            var targets = Broadcasts().Concat(others).Distinct().ToList();
            using (var u = new UdpClient(new IPEndPoint(IPAddress.Any, 0)) { EnableBroadcast = true })
            {
                try { u.Client.IOControl(-1744830452, new byte[] { 0, 0, 0, 0 }, null); } // ignore "port unreachable" (Windows)
                catch (Exception) { }
                bool done = false;
                var sender = Task.Run(() =>
                {
                    for (int round = 0; round < 3; round++)
                    {
                        int n = 0;
                        foreach (var t in targets)
                        {
                            try { u.Send(probe, probe.Length, new IPEndPoint(t, port)); } catch (SocketException) { }
                            if (++n % 64 == 0) Thread.Sleep(20);
                        }
                        Thread.Sleep(500);
                    }
                    Thread.Sleep(700);
                    done = true;
                });
                while (!done)
                {
                    if (!u.Client.Poll(100000, SelectMode.SelectRead)) continue;
                    try
                    {
                        var from = new IPEndPoint(IPAddress.Any, 0);
                        var j = Util.FromJson(Encoding.UTF8.GetString(u.Receive(ref from))) as Json;
                        if (Util.Str(j, "t") != "here") continue;
                        var id = Util.Str(j, "id");
                        found[id] = new Frame
                        {
                            Id = id, Name = Util.Str(j, "name"), Ip = from.Address.ToString(), Port = Convert.ToInt32(j["port"]),
                            Version = Util.Str(j, "version"), Orientation = Util.Str(j, "orientation"), Seen = DateTime.UtcNow,
                            KeyOk = Util.Str(j, "check") == Util.Hex(Util.Hmac(key, Encoding.ASCII.GetBytes("key check"), Encoding.UTF8.GetBytes(id)).Take(8).ToArray()),
                        };
                    }
                    catch (Exception e) when (e is SocketException || e is ArgumentException || e is InvalidOperationException || e is FormatException || e is KeyNotFoundException) { }
                }
                sender.Wait();
            }
            return found.Values.ToList();
        }
    }

    public static class UpdateFile
    {
        public static string Version(byte[] f)
        {
            if (f.Length < 12 || Encoding.ASCII.GetString(f, 0, 8) != "PFUPDATE") throw new FrameException("This is not a photo frame update file (.pfu).");
            int n = f[8] << 24 | f[9] << 16 | f[10] << 8 | f[11];
            if (n < 2 || n > 65536 || f.Length < 12 + n) throw new FrameException("The update file is damaged.");
            return Util.Str((Json)Util.FromJson(Encoding.UTF8.GetString(f, 12, n)), "version");
        }
    }

    /// Settings of this app, encrypted for the current Windows user.
    public class Store
    {
        public string FleetPassword = "";
        /// While a new password is being given to the frames: the one before, which some of them may still have.
        public string OldPassword = "";
        public string Networks = "";
        public int SortColumn;
        public bool SortDescending;
        /// A version of this app that Windows refused to start; it is not tried again by itself.
        public string Refused = "";
        /// Last values used for an SD card, so ten cards do not mean typing everything ten times.
        public Json Card = new Json();

        static string FileName
        {
            get
            {
                var d = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "PhotoFrameManager");
                Directory.CreateDirectory(d);
                return Path.Combine(d, "settings.dat");
            }
        }

        public static Store Load()
        {
            var s = new Store();
            try
            {
                var b = ProtectedData.Unprotect(File.ReadAllBytes(FileName), null, DataProtectionScope.CurrentUser);
                var j = (Json)Util.FromJson(Encoding.UTF8.GetString(b));
                s.FleetPassword = Util.Str(j, "fleet"); s.OldPassword = Util.Str(j, "fleet_old"); s.Networks = Util.Str(j, "networks"); s.Card = Util.Obj(j, "card");
                int old;
                if (!int.TryParse(Util.Str(j, "column"), out s.SortColumn) && int.TryParse(Util.Str(j, "sort"), out old) && old >= 0 && old < 8)
                    s.SortColumn = new[] { 0, 0, 1, 2, 3, 0, 4, 5 }[old]; // up to 1.3 there were columns for the orientation and the NAS
                s.SortDescending = Util.Bool(j, "descending"); s.Refused = Util.Str(j, "refused");
            }
            catch (Exception e) when (e is IOException || e is CryptographicException || e is ArgumentException || e is UnauthorizedAccessException) { }
            return s;
        }

        public void Save()
        {
            var j = new Json { { "fleet", FleetPassword }, { "fleet_old", OldPassword }, { "networks", Networks }, { "card", Card }, { "column", SortColumn }, { "descending", SortDescending }, { "refused", Refused } };
            // Never half a file: it may hold the only copy of the password.
            var part = FileName + ".part";
            File.WriteAllBytes(part, ProtectedData.Protect(Encoding.UTF8.GetBytes(Util.ToJson(j)), null, DataProtectionScope.CurrentUser));
            if (File.Exists(FileName)) File.Replace(part, FileName, null); else File.Move(part, FileName);
        }
    }
}
