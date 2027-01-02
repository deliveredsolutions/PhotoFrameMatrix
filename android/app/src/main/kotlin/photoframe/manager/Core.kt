// Talking to the frames. No Android user interface in here, so it also runs in plain unit tests.
// The counterpart on the frame is mgmt.rs; the Windows manager's version is Core.cs.
package photoframe.manager

import org.json.JSONArray
import org.json.JSONObject
import java.io.DataInputStream
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.Socket
import java.net.SocketTimeoutException
import java.nio.ByteBuffer
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Collections
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec

class FrameException(message: String) : Exception(message)

object Crypto {
    /** Only a password made by the Windows app, or something really long, withstands trying many. The same rule as Util.Strong there. */
    fun strong(p: String) = Regex("([a-z2-9]{4}-){3}[a-z2-9]{4}").matches(p) && p.toSet().size >= 7 || p.length >= 20 && p.toSet().size >= 10

    private val random = SecureRandom()
    fun random(n: Int) = ByteArray(n).also { random.nextBytes(it) }
    fun hex(b: ByteArray) = b.joinToString("") { "%02x".format(it.toInt() and 255) }

    fun hmac(key: ByteArray, vararg parts: ByteArray): ByteArray {
        val m = Mac.getInstance("HmacSHA256")
        m.init(SecretKeySpec(key, "HmacSHA256"))
        for (p in parts) m.update(p)
        return m.doFinal()
    }

    /** PBKDF2-HMAC-SHA256, 200,000 rounds; one block is exactly the 32 bytes needed. Takes about a second. */
    fun fleetKey(password: String): ByteArray {
        val m = Mac.getInstance("HmacSHA256")
        m.init(SecretKeySpec(password.toByteArray(), "HmacSHA256"))
        var u = m.doFinal("photo-frame-fleet-v1".toByteArray() + byteArrayOf(0, 0, 0, 1))
        val out = u.copyOf()
        for (round in 2..200_000) {
            u = m.doFinal(u)
            for (i in out.indices) out[i] = (out[i].toInt() xor u[i].toInt()).toByte()
        }
        return out
    }

    fun aes(mode: Int, key: ByteArray, iv: ByteArray, data: ByteArray): ByteArray {
        val c = Cipher.getInstance("AES/CBC/PKCS5Padding")
        c.init(mode, SecretKeySpec(key, "AES"), IvParameterSpec(iv))
        return c.doFinal(data)
    }
}

/** One encrypted connection to a frame. */
class Connection(ip: String, port: Int, key: ByteArray) : java.io.Closeable {
    private val socket = Socket()
    private val input: DataInputStream
    private val txEnc: ByteArray
    private val txMac: ByteArray
    private val rxEnc: ByteArray
    private val rxMac: ByteArray
    private var txSeq = 0L
    private var rxSeq = 0L
    private var greeted = false
    private var proven = false

    init {
        check(Thread.currentThread().name != "main") { "network on the main thread" }
        try {
            socket.tcpNoDelay = true
            socket.connect(InetSocketAddress(ip, port), 5000)
            socket.soTimeout = 20_000
        } catch (e: IOException) {
            socket.close()
            throw FrameException("Cannot reach $ip")
        }
        try {
            input = DataInputStream(socket.getInputStream().buffered(65536))
            val hello = read(20)
            if (String(hello, 0, 4, Charsets.ISO_8859_1) != "PFM1") throw FrameException("$ip is not a photo frame")
            val sn = hello.copyOfRange(4, 20)
            val cn = Crypto.random(16)
            write(cn)
            greeted = true
            fun k(label: String) = Crypto.hmac(key, label.toByteArray(), sn, cn)
            txEnc = k("c2s enc"); txMac = k("c2s mac"); rxEnc = k("s2c enc"); rxMac = k("s2c mac")
        } catch (e: FrameException) {
            socket.close()
            throw e
        }
    }

    private fun read(n: Int): ByteArray = try {
        ByteArray(n).also { input.readFully(it) }
    } catch (e: IOException) {
        // A frame that cannot verify the first message hangs up without a word.
        throw FrameException(if (greeted && !proven) "The frame refused the fleet password" else "The connection was lost")
    }

    private fun write(b: ByteArray) = try {
        socket.getOutputStream().write(b)
    } catch (e: IOException) {
        throw FrameException("The connection was lost")
    }

    private fun seq(v: Long) = ByteBuffer.allocate(8).putLong(v).array()

    private fun send(kind: Byte, data: ByteArray, off: Int = 0, len: Int = data.size) {
        val plain = ByteArray(len + 1)
        plain[0] = kind
        System.arraycopy(data, off, plain, 1, len)
        val iv = Crypto.random(16)
        val ct = Crypto.aes(Cipher.ENCRYPT_MODE, txEnc, iv, plain)
        val tag = Crypto.hmac(txMac, seq(txSeq++), iv, ct)
        write(ByteBuffer.allocate(4 + 48 + ct.size).putInt(48 + ct.size).put(iv).put(ct).put(tag).array())
    }

    private fun receive(): JSONObject {
        val n = ByteBuffer.wrap(read(4)).int
        if (n < 64 || n > (16 shl 20)) throw FrameException("Damaged answer from the frame")
        val rec = read(n)
        val iv = rec.copyOfRange(0, 16)
        val ct = rec.copyOfRange(16, n - 32)
        if (!MessageDigest.isEqual(Crypto.hmac(rxMac, seq(rxSeq++), iv, ct), rec.copyOfRange(n - 32, n)))
            throw FrameException("The frame uses a different fleet password")
        proven = true
        val p = Crypto.aes(Cipher.DECRYPT_MODE, rxEnc, iv, ct)
        val r = JSONObject(String(p, 1, p.size - 1, Charsets.UTF_8))
        if (r.has("error")) throw FrameException(r.getString("error"))
        return r
    }

    fun command(cmd: String, args: JSONObject = JSONObject()): Any? {
        args.put("cmd", cmd)
        send(0, args.toString().toByteArray())
        return receive().opt("ok")
    }

    /** Returns the version now waiting for its first start. */
    fun update(file: ByteArray, percent: (Int) -> Unit): String {
        command("update", JSONObject().put("size", file.size))
        val chunk = 256 shl 10
        var at = 0
        while (at < file.size) {
            val n = minOf(chunk, file.size - at)
            send(1, file, at, n)
            receive()
            at += n
            percent((at * 100L / file.size).toInt())
        }
        socket.soTimeout = 240_000 // writing and checking the SD card
        return receive().optString("ok")
    }

    override fun close() = try { socket.close() } catch (e: IOException) { }
}

/** The order is also the sorting order: what needs attention comes first. */
enum class Health { UNREACHABLE, UNHEALTHY, HEALTHY, UNKNOWN }

class Frame(val id: String) {
    @Volatile var name = ""
    @Volatile var ip = ""
    @Volatile var port = 0
    @Volatile var version = ""
    @Volatile var orientation = ""
    @Volatile var keyOk = false
    @Volatile var note = ""
    /** What this app is doing with the frame right now, e.g. installing an update. */
    @Volatile var busy: String? = null
    @Volatile var status: JSONObject? = null
    private var misses = 0

    fun open(key: ByteArray) = Connection(ip, port, key)

    fun refresh(key: ByteArray) {
        val s = open(key).use { it.command("status") } as? JSONObject ?: throw FrameException("Damaged answer from the frame")
        name = s.optString("name"); version = s.optString("version"); orientation = s.optString("orientation")
        status = s
        note = ""
    }

    /** One lost answer on Wi-Fi is no news; two in a row are. */
    fun poll(key: ByteArray) {
        try {
            refresh(key); misses = 0
        } catch (e: FrameException) {
            if (++misses > 1 || status == null) note = e.message!!
        }
    }

    /** Send an update and stay with the frame until it runs it - or has gone back. */
    fun install(key: ByteArray, file: ByteArray, say: (String) -> Unit): String {
        val want = open(key).use { c -> c.update(file) { say(if (it < 100) "Sending update $it%" else "Writing and checking") } }
        say("Restarting")
        val end = System.nanoTime() + 12 * 60 * 1_000_000_000L
        var seenDown = false
        while (System.nanoTime() < end) {
            Thread.sleep(3000)
            try { refresh(key) } catch (e: FrameException) { seenDown = true; continue }
            val s = status!!
            if (!seenDown && s.optDouble("uptime_secs", 0.0) > 60) continue // still the old system, about to restart
            if (s.optBoolean("on_trial")) { say("Checking the new version"); continue }
            val last = s.text("last_update")
            if (version == want && last.startsWith("updated")) return want
            if ("failed" in last) throw FrameException(last.sentence())
        }
        throw FrameException("The frame did not come back after the update. Switch it off and on again: it then starts the previous version.")
    }

    /** The Pi cannot measure its supply voltage, only notice when it is below about 4.63 V. Empty if the frame does not say. */
    fun supply(ago: (Long) -> String): String {
        val dips = status?.optInt("power_dips", -1) ?: -1
        val last = status?.optLong("power_last_secs", -1) ?: -1
        return when {
            dips < 0 -> ""
            dips == 0 -> "Fine, never below 4.63 V"
            last in 0..3 -> "Too low now, below 4.63 V"
            else -> "Too low " + (if (dips == 1) "once" else "$dips times") + if (last < 0) "" else ", last ${ago(last)} ago"
        }
    }

    /** A dip within the last day. A frame restarted since then starts counting anew. */
    val lowPower: Boolean get() { val s = status ?: return false; return s.optInt("power_dips") > 0 && s.optInt("power_last_secs", 86400) < 86400 }

    /** Everything that needs attention, in words. Empty for a healthy frame. */
    fun problems(): List<String> {
        val s = status ?: return emptyList()
        val p = ArrayList<String>()
        val sync = s.text("sync")
        if (s.text("panel_problem") != "") p += s.text("panel_problem")
        if (s.optBoolean("on_trial")) p += "Checking the new version"
        else if (s.text("update_blocked") != "") p += "No updates: " + s.text("update_blocked")
        if ("failed" in s.text("last_update")) p += s.text("last_update")
        if (s.text("slot") == "rescue") p += "Running the rescue system"
        val temp = s.optDouble("temperature", 0.0)
        if (temp >= 80) p += "Too hot: ${temp.toInt()} °C"
        val nasFailed = s.has("nas_online") && !s.isNull("nas_online") && !s.optBoolean("nas_online")
        if (sync.startsWith("Display problem") || (nasFailed && !s.optBoolean("syncing") && !nasJustOff(sync))) p += sync
        if (lowPower) p += "Low power: the supply voltage dropped ${s.optInt("power_dips").let { if (it == 1) "once" else "$it times" }}. Use a stronger power supply or a shorter cable"
        if (s.optInt("photos") == 0) p += "No photos yet"
        return p
    }

    /** A NAS that is switched off is normal: the frame carries on with its own copies. */
    private fun nasJustOff(sync: String) = sync.endsWith("is offline") || sync.startsWith("connection to the NAS lost") ||
        sync == "the NAS stopped responding" || sync == "Waiting for the network"

    val health: Health get() = when {
        busy != null || !keyOk -> Health.UNHEALTHY
        note != "" -> Health.UNREACHABLE
        status == null -> Health.UNKNOWN
        problems().isNotEmpty() -> Health.UNHEALTHY
        else -> Health.HEALTHY
    }

    fun statusText(): String {
        busy?.let { return it }
        if (!keyOk) return "Uses a different fleet password"
        if (note != "") return "Not reachable (switched off?)"
        val s = status ?: return ""
        val p = s.optJSONArray("sync_progress")
        // Whether the NAS is on is the same for all frames and has a place of its own.
        val sync = if (s.optBoolean("syncing") && p != null && p.optInt(1) > 0) "Copying photo ${p.optInt(0) + 1} of ${p.optInt(1)}" else s.text("sync").let { if (nasJustOff(it)) "" else it }
        val all = ArrayList(problems())
        if (sync != "" && sync !in all) all += sync
        if (all.isEmpty()) all += "OK"
        if (s.optBoolean("paused")) all.add(0, "Paused by touch")
        return all.joinToString(". ") { it.sentence() }
    }

    /** Whether this frame reaches the NAS; null while it has not tried yet. */
    val nas: Boolean? get() = status?.let { if (!it.has("nas_online") || it.isNull("nas_online")) null else it.optBoolean("nas_online") }

    /** The NAS as all reachable frames see it. */
    class Nas(val word: String, val note: String, val light: Health)

    companion object {
        fun nas(frames: List<Frame>): Nas {
            val known = frames.filter { it.nas != null }
            val up = known.count { it.nas == true }
            val refused = known.filter { it.nas == false && !it.nasJustOff(it.status!!.text("sync")) }
            return when {
                known.isEmpty() -> Nas("-", "Not checked yet", Health.UNKNOWN)
                refused.isNotEmpty() -> Nas("Problem", "See " + refused.joinToString(", ") { it.name }, Health.UNHEALTHY)
                up == known.size -> Nas("Online", if (up == 1) "The frame reaches it" else "All frames reach it", Health.HEALTHY)
                up == 0 -> Nas("Offline", "Photos come from the SD cards", Health.UNKNOWN)
                else -> Nas("$up of ${known.size}", "Not reached by " + known.filter { it.nas == false }.joinToString(", ") { it.name }, Health.UNHEALTHY)
            }
        }
    }
}

/** optString turns a JSON null into the word "null"; this does not. */
fun JSONObject.text(k: String): String = if (isNull(k)) "" else optString(k, "")
fun String.sentence() = if (isEmpty()) this else substring(0, 1).uppercase() + substring(1)

object Search {
    const val PORT = 47800

    /** Accepts "10.10.40.0/24", "10.10.40.17" and several of them separated by commas or spaces. */
    fun expand(text: String): List<String> = text.split(',', ';', ' ', '\n').filter { it.isNotBlank() }.flatMap { part ->
        val bad = FrameException("\"$part\" is not an address or a network like 10.10.40.0/24")
        val m = Regex("""(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})(?:/(\d{1,2}))?""").matchEntire(part) ?: throw bad
        val o = m.groupValues.subList(1, 5).map { it.toLong() }
        val bits = m.groupValues[5].ifEmpty { "32" }.toInt()
        if (o.any { it > 255 } || bits > 32) throw bad
        if (bits < 20) throw FrameException("\"$part\" is too large to search; use /20 or smaller")
        val size = 1L shl (32 - bits)
        val base = o.fold(0L) { a, b -> a * 256 + b } / size * size
        (0 until size).filter { size <= 2 || (it != 0L && it != size - 1) }.map { i ->
            val a = base + i
            "${a shr 24}.${a shr 16 and 255}.${a shr 8 and 255}.${a and 255}"
        }
    }

    private fun broadcasts(): List<InetAddress> = (NetworkInterface.getNetworkInterfaces()?.let { Collections.list(it) } ?: emptyList<NetworkInterface>())
        .filter { try { it.isUp && !it.isLoopback } catch (e: IOException) { false } }
        .flatMap { it.interfaceAddresses }.filter { it.address is Inet4Address }.mapNotNull { it.broadcast }

    /** Broadcasts reach frames on the phone's own network; other networks (VLANs) are asked address by address. */
    fun run(key: ByteArray, others: Collection<String>): List<Frame> {
        val found = LinkedHashMap<String, Frame>()
        DatagramSocket().use { s ->
            s.broadcast = true
            s.soTimeout = 100
            val probe = """{"t":"probe"}""".toByteArray()
            val targets = (broadcasts() + others.map { InetAddress.getByName(it) }).distinct()
            val sender = Thread {
                repeat(3) {
                    targets.forEachIndexed { i, t ->
                        try { s.send(DatagramPacket(probe, probe.size, t, PORT)) } catch (e: IOException) { }
                        if (i % 64 == 63) Thread.sleep(20)
                    }
                    Thread.sleep(500)
                }
                Thread.sleep(700)
            }
            sender.start()
            val buf = ByteArray(4096)
            while (sender.isAlive) {
                val p = DatagramPacket(buf, buf.size)
                try { s.receive(p) } catch (e: SocketTimeoutException) { continue } catch (e: IOException) { continue }
                val j = try { JSONObject(String(p.data, 0, p.length, Charsets.UTF_8)) } catch (e: org.json.JSONException) { continue }
                if (j.optString("t") != "here" || j.optString("id") == "") continue
                val id = j.optString("id")
                found[id] = Frame(id).apply {
                    name = j.text("name"); ip = p.address.hostAddress!!; port = j.optInt("port")
                    version = j.text("version"); orientation = j.text("orientation")
                    keyOk = j.optString("check") == Crypto.hex(Crypto.hmac(key, "key check".toByteArray(), id.toByteArray()).copyOf(8))
                }
            }
        }
        return found.values.toList()
    }
}

object UpdateFile {
    fun version(f: ByteArray): String {
        if (f.size < 12 || String(f, 0, 8, Charsets.ISO_8859_1) != "PFUPDATE") throw FrameException("This is not a photo frame update file (.pfu).")
        val n = ByteBuffer.wrap(f, 8, 4).int
        if (n < 2 || n > 65536 || f.size < 12 + n) throw FrameException("The update file is damaged.")
        return JSONObject(String(f, 12, n, Charsets.UTF_8)).optString("version")
    }
}

/** Ways to order the list. */
enum class SortBy(val label: String, val text: (Frame) -> String) {
    STATUS("Status", { it.statusText() }), NAME("Name", { it.name }), ORIENTATION("Orientation", { it.orientation }),
    ADDRESS("Address", { it.ip }), VERSION("Version", { it.version }), PHOTOS("Photos", { it.status?.text("photos") ?: "" }),
    SHOWING("Now showing", { it.status?.text("showing") ?: "" })
}

object Order {
    private val pieces = Regex("""\d+|\D+""")

    /** Numbers inside a text count as numbers: "Frame 2" before "Frame 10". */
    fun natural(a: String, b: String): Int {
        val x = pieces.findAll(a).map { it.value }.toList()
        val y = pieces.findAll(b).map { it.value }.toList()
        for (i in 0 until minOf(x.size, y.size)) {
            val c = if (x[i][0].isDigit() && y[i][0].isDigit()) x[i].toBigInteger().compareTo(y[i].toBigInteger()) else x[i].compareTo(y[i], ignoreCase = true)
            if (c != 0) return c
        }
        return x.size.compareTo(y.size)
    }

    /** Works on a snapshot, because polling may change the values while the list is being sorted. */
    fun sort(frames: Collection<Frame>, by: SortBy, descending: Boolean): List<Frame> {
        class Row(val f: Frame) { val health = f.health; val text = by.text(f); val name = f.name }
        val sign = if (descending) -1 else 1
        return frames.map { Row(it) }.sortedWith(Comparator { a, b ->
            if (by == SortBy.STATUS && a.health != b.health) return@Comparator sign * a.health.compareTo(b.health)
            // Frames without a value (switched off, say) stay at the end either way round.
            if ((a.text == "") != (b.text == "")) return@Comparator if (a.text == "") 1 else -1
            val c = natural(a.text, b.text)
            if (c != 0) return@Comparator sign * c
            natural(a.name, b.name).let { if (it != 0) it else a.f.id.compareTo(b.f.id) }
        }).map { it.f }
    }
}

class Choice(val value: String, val label: String) { override fun toString() = label }

/** The settings of a frame, their wording, and the rules a form has to check. Shared by both forms. */
object Fields {
    class Field(val key: String, val label: String, val head: String?, val choices: List<Choice>? = null, val secret: Boolean = false, val number: Boolean = false)

    val all = listOf(
        Field("name", "Name", "Frame"),
        Field("orientation", "Orientation", "Display", listOf(Choice("landscape", "Landscape"), Choice("portrait", "Portrait"))),
        Field("flip", "Mounting", null, listOf(Choice("false", "Normal"), Choice("true", "Upside down (turn picture by 180°)"))),
        Field("panel", "Panel type", null, listOf(
            Choice("10_1_inch", "10.1inch DSI LCD (C), 1280x800"), Choice("10_1_inch_i2c1", "10.1inch DSI LCD (C), touch switch set to I2C1"),
            Choice("10_1_inch_a", "10.1-DSI-TOUCH-A, 800x1280"), Choice("10_1_inch_b", "10.1-DSI-TOUCH-B, 720x1280"),
            Choice("ili79600", "10.1inch Raspberry Pi Touch Display 2, 1200x1920"), Choice("hdmi", "HDMI monitor (for testing)"))),
        Field("fit", "Photo shape", null, listOf(Choice("auto", "Fill the screen unless much would be cut off"),
            Choice("fill", "Always fill the screen"), Choice("fit", "Always show the whole photo"))),
        // Only from version 1.1 on: not on the form for SD cards, which may hold an older image that would refuse it.
        Field("caption", "Caption", null, listOf(Choice("both", "Date and place"), Choice("date", "Date only"), Choice("place", "Place only"), Choice("off", "No caption"))),
        Field("refresh_min", "Shortest time (seconds)", "Slideshow", number = true),
        Field("refresh_max", "Longest time (seconds)", null, number = true),
        Field("nas.path", "Folder", "NAS"), Field("nas.username", "User name", null), Field("nas.password", "Password", null, secret = true),
        Field("sync_minutes", "Look for changes every (minutes)", null, number = true),
        Field("wifi.ssid", "Network name (SSID)", "Wi-Fi"), Field("wifi.password", "Password", null, secret = true))

    fun defaultPath(orientation: String) = """\\10.10.1.254\photoframe\""" + orientation

    val cardDefaults = mapOf("name" to "Frame 1", "orientation" to "landscape", "flip" to "false", "panel" to "10_1_inch", "fit" to "auto",
        "refresh_min" to "20", "refresh_max" to "40", "nas.path" to defaultPath("landscape"), "nas.username" to "", "nas.password" to "",
        "sync_minutes" to "15", "wifi.ssid" to "", "wifi.password" to "")

    fun read(config: JSONObject, key: String): String {
        val p = key.split('.')
        return if (p.size == 1) config.text(key) else config.optJSONObject(p[0])?.text(p[1]) ?: ""
    }

    /** "wifi.ssid" becomes {"wifi":{"ssid":..}}, the layout the frame expects. */
    fun toJson(values: Map<String, String>): JSONObject {
        val r = JSONObject()
        for ((k, raw) in values) {
            val f = all.first { it.key == k }
            val v: Any = when {
                f.number -> raw.trim().toIntOrNull() ?: throw FrameException("Please enter whole numbers for the times.")
                k == "flip" -> raw == "true"
                f.secret -> raw
                else -> raw.trim()
            }
            val p = k.split('.')
            if (p.size == 1) r.put(k, v)
            else (r.optJSONObject(p[0]) ?: JSONObject().also { r.put(p[0], it) }).put(p[1], v)
        }
        if (r.has("refresh_min") && r.has("refresh_max") && r.getInt("refresh_min") > r.getInt("refresh_max"))
            throw FrameException("The shortest time must not be greater than the longest time.")
        return r
    }

    /** What goes onto an SD card as frame-setup.json. */
    fun cardFile(values: Map<String, String>, key: ByteArray): String {
        if (values["name"].isNullOrBlank()) throw FrameException("Please give the frame a name.")
        if (values["wifi.ssid"].isNullOrBlank()) throw FrameException("Please enter the Wi-Fi network name.")
        val n = values["wifi.password"]!!.length
        if (n != 0 && n !in 8..63) throw FrameException("A Wi-Fi password has 8 to 63 characters.")
        return toJson(values).put("fleet_key", Crypto.hex(key)).toString()
    }

    /** "Frame 3" -> "Frame 4" */
    fun next(name: String): String {
        val d = name.takeLastWhile { it in '0'..'9' }
        return d.toIntOrNull()?.let { name.dropLast(d.length) + (it + 1) } ?: name
    }
}

fun JSONArray.strings() = (0 until length()).map { optString(it) }
