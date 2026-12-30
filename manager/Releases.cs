// New versions from GitHub: finding, downloading and checking them, and replacing this app's own file.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;

namespace PhotoFrameManager
{
    using Json = Dictionary<string, object>;

    public class Download
    {
        public string Name, Url, Sha256;
        public long Size;
    }

    /// The latest published release. Drafts and test versions never show up here.
    public class Release
    {
        /// Changed only by the tests.
        public static string Api = "https://api.github.com/repos/deliveredsolutions/PhotoFrameMatrix/releases/latest";
        public static string Files = "https://github.com/deliveredsolutions/PhotoFrameMatrix/releases/download/";

        public string Version;
        public readonly List<Download> Downloads = new List<Download>();

        /// "1.10.0" is newer than "1.9.2", and "1.3.0" newer than its test version "1.3.0-beta". Anything unreadable counts as old.
        public static bool Newer(string a, string b) { return Compare(a, b) > 0; }
        static int Compare(string a, string b)
        {
            int[] x = Numbers(a), y = Numbers(b);
            for (int i = 0; i < 4; i++) if (x[i] != y[i]) return x[i].CompareTo(y[i]);
            return 0;
        }
        static int[] Numbers(string v)
        {
            var p = (v ?? "").Trim().TrimStart('v').Split(new[] { '-' }, 2);
            var n = new int[4]; var d = p[0].Split('.');
            for (int i = 0; i < 3 && i < d.Length; i++)
                if (!int.TryParse(d[i], NumberStyles.None, CultureInfo.InvariantCulture, out n[i])) return new int[4];
            n[3] = p.Length == 1 ? 1 : 0;
            return n;
        }

        static HttpWebRequest Ask(string url)
        {
            var r = (HttpWebRequest)WebRequest.Create(url);
            r.UserAgent = "PhotoFrameManager/" + Self.Version; r.Timeout = 20000; r.ReadWriteTimeout = 30000;
            return r;
        }

        /// Null if nothing has been published yet.
        public static Release Latest()
        {
            try
            {
                var q = Ask(Api); q.Accept = "application/vnd.github+json";
                using (var a = q.GetResponse()) using (var s = new StreamReader(a.GetResponseStream(), Encoding.UTF8)) return Read(s.ReadToEnd());
            }
            catch (WebException e)
            {
                var h = e.Response as HttpWebResponse;
                if (h != null && h.StatusCode == HttpStatusCode.NotFound) return null;
                throw new FrameException("GitHub could not be asked for new versions: " + e.Message);
            }
            catch (IOException e) { throw new FrameException("GitHub could not be asked for new versions: " + e.Message); }
        }

        public static Release Read(string json)
        {
            Json j;
            try { j = Util.FromJson(json) as Json; } catch (ArgumentException) { j = null; }
            if (j == null || Util.Str(j, "tag_name") == "") throw new FrameException("GitHub's answer could not be understood.");
            if (Util.Bool(j, "draft") || Util.Bool(j, "prerelease")) return null;
            var r = new Release { Version = Util.Str(j, "tag_name").TrimStart('v') };
            object list;
            foreach (var a in ((j.TryGetValue("assets", out list) ? list as object[] : null) ?? new object[0]).OfType<Json>())
            {
                long size; long.TryParse(Util.Str(a, "size"), out size);
                string sum = Util.Str(a, "digest"), url = Util.Str(a, "browser_download_url");
                // Without a checksum, or from anywhere else, a file is of no use.
                if (sum.StartsWith("sha256:") && sum.Length == 71 && url.StartsWith(Files, StringComparison.Ordinal) && size > 0)
                    r.Downloads.Add(new Download { Name = Util.Str(a, "name"), Url = url, Size = size, Sha256 = sum.Substring(7).ToLowerInvariant() });
            }
            return r;
        }

        public Download App { get { return Downloads.FirstOrDefault(d => d.Name == "PhotoFrameManager.exe"); } }
        public Download Frames { get { return Downloads.FirstOrDefault(d => d.Name == "photoframe-" + Version + ".pfu"); } }

        /// The whole file in memory, checked. `say` hears the percentage.
        public static byte[] Get(Download d, Action<int> say)
        {
            if (d.Size > 200L << 20) throw new FrameException(d.Name + " is too large.");
            try
            {
                using (var a = Ask(d.Url).GetResponse()) using (var s = a.GetResponseStream())
                {
                    var all = new byte[d.Size]; int n = 0, k;
                    while (n < all.Length && (k = s.Read(all, n, Math.Min(65536, all.Length - n))) > 0) { n += k; say((int)(100L * n / all.Length)); }
                    if (n < all.Length || s.ReadByte() >= 0) throw new FrameException("The download of " + d.Name + " is incomplete. Please try again.");
                    if (Sum(all) != d.Sha256) throw new FrameException("The download of " + d.Name + " is damaged. Please try again.");
                    return all;
                }
            }
            catch (Exception e) when (e is WebException || e is IOException) { throw new FrameException("The download of " + d.Name + " failed: " + e.Message); }
        }

        public static string Sum(byte[] b) { using (var h = SHA256.Create()) return Util.Hex(h.ComputeHash(b)); }

        /// Which frames "Update all" changes, and in words why the others are left out.
        public static List<Frame> Behind(IEnumerable<Frame> all, string version, List<string> left)
        {
            var go = new List<Frame>();
            foreach (var f in all)
            {
                if (f.Version != "" && !Newer(version, f.Version)) continue;
                var no = Util.Str(f.Status, "update_blocked");
                if (!f.KeyOk) left.Add(f.Name + ": uses a different fleet password");
                else if (f.Note != "" || f.Status == null) left.Add(f.Name + ": not reachable");
                else if (no != "") left.Add(f.Name + ": " + no);
                else go.Add(f);
            }
            return go;
        }
    }

    /// This app's own program file. Windows allows renaming a running program, but not overwriting it.
    ///   PhotoFrameManager.exe      in use
    ///   PhotoFrameManager.exe.new  downloaded and checked, waits for the next start
    ///   PhotoFrameManager.exe.old  the previous one, until the new one has shown that it runs
    public static class Self
    {
        public static string Path = Assembly.GetExecutingAssembly().Location;
        public static string Version { get { return Assembly.GetExecutingAssembly().GetName().Version.ToString(3); } }
        static string New { get { return Path + ".new"; } }
        static string Old { get { return Path + ".old"; } }

        /// Puts a checked download next to the running program. Throws if the folder cannot be written to.
        public static void Prepare(byte[] file)
        {
            try
            {
                File.WriteAllBytes(New + ".part", file);
                File.Delete(New); File.Move(New + ".part", New);
            }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { throw new FrameException("The new version could not be saved next to the app: " + e.Message); }
        }

        /// The version waiting for the next start, or null.
        public static string Waiting()
        {
            try { return File.Exists(New) ? AssemblyName.GetAssemblyName(New).Version.ToString(3) : null; }
            catch (Exception e) when (e is IOException || e is BadImageFormatException || e is UnauthorizedAccessException || e is System.Security.SecurityException) { Remove(New); return null; }
        }

        static void Remove(string p) { try { File.Delete(p); } catch (Exception e) when (e is IOException || e is UnauthorizedAccessException) { } }

        /// Changes over to the waiting version. Null if that now runs and this one must end; otherwise what went wrong, with
        /// the present version back in place.
        public static string Swap(Func<ProcessStartInfo, Process> start = null)
        {
            try { Remove(Old); File.Move(Path, Old); File.Move(New, Path); }
            catch (Exception e) when (e is IOException || e is UnauthorizedAccessException)
            {
                if (!File.Exists(Path) && File.Exists(Old)) File.Move(Old, Path);
                return "The new version could not be put in place: " + e.Message;
            }
            string bad;
            try
            {
                var p = (start ?? Process.Start)(new ProcessStartInfo(Path, "--updated") { UseShellExecute = false });
                // Something that ends at once did not work.
                if (!p.WaitForExit(4000)) return null;
                bad = "it ended by itself";
            }
            catch (Win32Exception e) { bad = e.Message; } // for example Smart App Control
            Remove(Path);
            if (File.Exists(Path)) File.Move(Path, New + ".bad");
            File.Move(Old, Path);
            return "Windows did not start the new version (" + bad + "). The present version stays in use.";
        }

        /// Called by a new version once its window is up.
        public static void Settled() { Remove(Old); Remove(New + ".bad"); Remove(New + ".part"); }
    }
}
