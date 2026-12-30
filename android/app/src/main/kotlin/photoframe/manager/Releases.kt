// New versions from GitHub: finding, downloading and checking them. The Windows manager's version is Releases.cs.
package photoframe.manager

import org.json.JSONException
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

class Download(val name: String, val url: String, val size: Long, val sha256: String)

/** The latest published release. Drafts and test versions never show up here. */
class Release(val version: String, val downloads: List<Download>) {
    val app get() = downloads.firstOrNull { it.name == "PhotoFrames.apk" }
    val frames get() = downloads.firstOrNull { it.name == "photoframe-$version.pfu" }

    companion object {
        /** Changed only by the tests. */
        var api = "https://api.github.com/repos/deliveredsolutions/PhotoFrameMatrix/releases/latest"
        var files = "https://github.com/deliveredsolutions/PhotoFrameMatrix/releases/download/"
        var agent = "PhotoFrames"

        /** "1.10.0" is newer than "1.9.2", and "1.3.0" newer than its test version "1.3.0-beta". Anything unreadable counts as old. */
        fun newer(a: String, b: String): Boolean {
            val x = numbers(a); val y = numbers(b)
            for (i in 0 until 4) if (x[i] != y[i]) return x[i] > y[i]
            return false
        }

        private fun numbers(v: String): IntArray {
            val main = v.trim().trimStart('v').substringBefore('-')
            val n = IntArray(4)
            for ((i, p) in main.split('.').take(3).withIndex()) n[i] = p.toIntOrNull() ?: return IntArray(4)
            n[3] = if ('-' in v) 0 else 1
            return n
        }

        private fun ask(url: String) = (URL(url).openConnection() as HttpURLConnection).apply {
            connectTimeout = 15_000; readTimeout = 30_000
            setRequestProperty("User-Agent", agent); setRequestProperty("Accept", "application/vnd.github+json, application/octet-stream")
        }

        /** Null if nothing has been published yet. */
        fun latest(): Release? {
            try {
                val c = ask(api)
                try {
                    return when (val r = c.responseCode) {
                        200 -> read(c.inputStream.use { it.readBytes() }.toString(Charsets.UTF_8))
                        404 -> null
                        else -> throw IOException("answer $r")
                    }
                } finally { c.disconnect() }
            } catch (e: IOException) { throw FrameException("GitHub could not be asked for new versions (${e.message}).") }
        }

        fun read(json: String): Release? {
            val j = try { JSONObject(json) } catch (e: JSONException) { throw FrameException("GitHub's answer could not be understood.") }
            if (j.text("tag_name") == "") throw FrameException("GitHub's answer could not be understood.")
            if (j.optBoolean("draft") || j.optBoolean("prerelease")) return null
            val a = j.optJSONArray("assets")
            val all = (0 until (a?.length() ?: 0)).mapNotNull { a!!.optJSONObject(it) }.mapNotNull { x ->
                val sum = x.text("digest"); val url = x.text("browser_download_url"); val size = x.optLong("size")
                // Without a checksum, or from anywhere else, a file is of no use.
                if (sum.startsWith("sha256:") && sum.length == 71 && url.startsWith(files) && size > 0) Download(x.text("name"), url, size, sum.substring(7).lowercase()) else null
            }
            return Release(j.text("tag_name").trimStart('v'), all)
        }

        /** The whole file in memory, checked. `say` hears the percentage. */
        fun get(d: Download, say: (Int) -> Unit): ByteArray {
            if (d.size > (200 shl 20)) throw FrameException("${d.name} is too large.")
            val all = ByteArray(d.size.toInt()); var n = 0; var more = false
            try {
                val c = ask(d.url)
                try {
                    if (c.responseCode != 200) throw IOException("answer ${c.responseCode}")
                    c.inputStream.use { s ->
                        while (n < all.size) { val k = s.read(all, n, minOf(65536, all.size - n)); if (k < 0) break; n += k; say((100L * n / all.size).toInt()) }
                        more = n == all.size && s.read() >= 0
                    }
                } finally { c.disconnect() }
            } catch (e: IOException) { throw FrameException("The download of ${d.name} failed (${e.message}).") }
            if (n < all.size || more) throw FrameException("The download of ${d.name} is incomplete. Please try again.")
            if (Crypto.hex(MessageDigest.getInstance("SHA-256").digest(all)) != d.sha256) throw FrameException("The download of ${d.name} is damaged. Please try again.")
            return all
        }

        /** Which frames "Update all" changes, and in words why the others are left out. */
        fun behind(all: Collection<Frame>, version: String, left: MutableList<String> = ArrayList()): List<Frame> = all.filter { f ->
            if (f.version != "" && !newer(version, f.version)) return@filter false
            val no = f.status?.text("update_blocked") ?: ""
            val why = if (!f.keyOk) "uses a different fleet password" else if (f.note != "" || f.status == null) "not reachable" else no
            if (why != "") left += "${f.name}: $why"
            why == ""
        }
    }
}
