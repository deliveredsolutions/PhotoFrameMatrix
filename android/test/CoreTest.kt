// Runs on a normal Java machine: rules of the app, and its network code against live frames.
// Usage: CoreTest <fleet password> [networks]
import photoframe.manager.*
import org.json.JSONObject
import kotlin.system.exitProcess

var bad = 0
fun same(what: String, got: Any?, want: Any?) { println((if (got == want) "PASS " else "FAIL ") + what + ": " + got); if (got != want) bad++ }
fun fails(what: String, part: String, f: () -> Unit) { val m = try { f(); "nothing refused" } catch (e: FrameException) { e.message!! }; println((if (part in m) "PASS " else "FAIL ") + what + ": " + m); if (part !in m) bad++ }

fun frame(id: String, name: String, ip: String, ver: String, status: String?) = Frame(id).apply {
    this.name = name; this.ip = ip; version = ver; keyOk = true; orientation = "landscape"
    this.status = status?.let { JSONObject(it) }; if (status == null) note = "off"
}

fun main(a: Array<String>) = Thread {
    if (a.size == 4 && a[1] == "install") { // <password> install <port> <file>: see ../../tests/manager_update.py
        val f = Frame("x").apply { ip = "127.0.0.1"; port = a[2].toInt() }; var last = ""
        println("RESULT " + try { "installed " + f.install(Crypto.fleetKey(a[0]), java.io.File(a[3]).readBytes()) { if (it != last && '%' !in it) println("  $it"); last = it } } catch (e: FrameException) { e.message })
        exitProcess(0)
    }
    same("key is the same as in Windows", Crypto.hex(Crypto.fleetKey("test fleet")), java.math.BigInteger(1, javax.crypto.SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256")
        .generateSecret(javax.crypto.spec.PBEKeySpec("test fleet".toCharArray(), "photo-frame-fleet-v1".toByteArray(), 200000, 256)).encoded).toString(16).padStart(64, '0'))
    same("networks", listOf("10.10.40.0/24", "10.10.40.7", "10.0.0.4/30, 10.1.1.1").map { Search.expand(it).size }, listOf(254, 1, 3))
    same("network edges", Search.expand("10.10.40.99/24").let { it.first() + " " + it.last() }, "10.10.40.1 10.10.40.254")
    for (x in listOf("10.1", "10.0.0.0/8", "abc", "1.2.3.4/33", "1.2.3.400")) fails("bad network", "\"$x\"") { Search.expand(x) }
    val ok = """"photos":54,"nas_online":true,"sync":"54 photos, 0 new","slot":"A","temperature":52.1,"last_update":"updated to 1.0.2","update_blocked":null"""
    fun h(extra: String) = frame("x", "x", "", "", "{$ok$extra}").let { "${it.health} ${it.statusText()}" }
    same("healthy", h(""), "HEALTHY 54 photos, 0 new")
    fun repl(k: String, v: String) = JSONObject("{$ok}").put(k, JSONObject("{\"v\":$v}").get("v")).toString().let { j -> frame("x", "x", "", "", j).let { "${it.health} ${it.statusText()}" } }
    same("no photos", repl("photos", "0"), "UNHEALTHY No photos yet. 54 photos, 0 new")
    same("panel", h(""","panel_problem":"The panel does not answer""""), "UNHEALTHY The panel does not answer. 54 photos, 0 new")
    same("failed update", repl("last_update", "\"update to 2 failed; went back to 1\""), "UNHEALTHY Update to 2 failed; went back to 1. 54 photos, 0 new")
    same("supply voltage", listOf("", ""","power_dips":0,"power_last_secs":null""", ""","power_dips":1,"power_last_secs":1""", ""","power_dips":3,"power_last_secs":90""").map { x -> frame("x", "x", "", "", "{$ok$x}").supply { "$it s" } },
        listOf("", "Fine, never below 4.63 V", "Too low now, below 4.63 V", "Too low 3 times, last 90 s ago"))
    same("copying", JSONObject("{$ok}").put("syncing", true).put("sync_progress", org.json.JSONArray("[2,9]")).toString().let { frame("x", "x", "", "", it).statusText() }, "Copying photo 3 of 9")
    for ((text, want) in listOf("NAS 10.10.1.254 is offline" to "HEALTHY", "NAS refused the username or password" to "UNHEALTHY"))
        same(text, frame("x", "x", "", "", JSONObject("{$ok}").put("nas_online", false).put("sync", text).toString()).health.toString(), want)
    fun n(online: Boolean?, sync: String) = frame("n", "N$online", "", "", JSONObject("{$ok}").put("nas_online", online ?: JSONObject.NULL).put("sync", sync).toString())
    same("strong passwords", listOf("k4mw-9xqe-pt37-hvc2", "correct horse battery staple", "photoframes", "aaaa-aaaa-aaaa-aaaa", "Summer2026!").map { Crypto.strong(it) }, listOf(true, true, false, false, false))
    same("NAS off is not in the status", n(false, "NAS 10.10.1.254 is offline").statusText(), "OK")
    val off = n(false, "the NAS stopped responding"); val on = n(true, "x")
    same("NAS in one place", listOf(listOf(on, on), listOf(off, off), listOf(on, off, on), listOf(on, n(false, "NAS refused the username or password")), listOf(n(null, "x"))).map { l -> Frame.nas(l).let { it.word + ": " + it.note } },
        listOf("Online: All frames reach it", "Offline: Photos come from the SD cards", "2 of 3: Not reached by Nfalse", "Problem: See Nfalse", "-: Not checked yet"))
    val fs = listOf(frame("a", "Frame 10", "10.10.40.9", "1.0.10", """{"photos":250,"sync":"x"}"""), frame("b", "Frame 2", "10.10.40.101", "1.0.9", """{"photos":1000,"sync":"x"}"""),
        frame("c", "frame 1", "10.10.40.20", "1.0.1", """{"photos":0,"sync":"x"}"""), frame("d", "Attic", "10.10.40.100", "", null))
    fun o(by: SortBy, d: Boolean = false) = Order.sort(fs, by, d).joinToString("") { it.id }
    same("orders", listOf(o(SortBy.NAME), o(SortBy.NAME, true), o(SortBy.ADDRESS), o(SortBy.VERSION), o(SortBy.PHOTOS), o(SortBy.PHOTOS, true), o(SortBy.STATUS)), listOf("dcba", "abcd", "acdb", "cbad", "cabd", "bacd", "dcba"))
    same("next name", listOf("Frame 9", "Hall", "2").map { Fields.next(it) }, listOf("Frame 10", "Hall", "3"))
    fails("times", "shortest") { Fields.toJson(mapOf("refresh_min" to "50", "refresh_max" to "40")) }
    fails("not a number", "whole numbers") { Fields.toJson(mapOf("refresh_min" to "")) }
    fails("Wi-Fi password", "8 to 63") { Fields.cardFile(Fields.cardDefaults + mapOf("wifi.ssid" to "a", "wifi.password" to "short"), ByteArray(32)) }
    fails("wrong file", "not a photo frame update") { UpdateFile.version(ByteArray(100)) }
    a.getOrNull(1)?.let { same("update file", UpdateFile.version(java.io.File(it).readBytes()), "1.0.2") }
    if (a.isNotEmpty()) {
        val key = Crypto.fleetKey(a[0])
        val found = Search.run(key, Search.expand(a.getOrElse(1) { "" }))
        found.forEach { it.refresh(key) }
        same("live frames", found.map { it.name + it.keyOk }.sorted().size, 10)
        println("     " + found.joinToString { "${it.name} ${it.ip} ${it.health}" })
        val f = found[0]
        f.open(key).use { c ->
            c.command("set_config", JSONObject().put("set", Fields.toJson(mapOf("refresh_max" to "57", "nas.username" to "Jäg,\"er"))))
            val g = c.command("get_config") as JSONObject
            same("settings arrive", Fields.read(g, "refresh_max") + Fields.read(g, "nas.username"), "57Jäg,\"er")
            same("log", c.command("log").toString().startsWith("Photo frame report"), true)
            fails("frame refuses nonsense", "refresh times") { c.command("set_config", JSONObject().put("set", JSONObject("""{"refresh_min":999}"""))) }
        }
        fails("wrong password", "fleet password") { f.open(ByteArray(32)).use { it.command("status") } }
        same("wrong password is noticed in the search", Search.run(ByteArray(32), emptyList()).any { it.keyOk }, false)
        fails("nobody there", "Cannot reach") { Connection("127.0.0.1", 9, key) }
    }
    println(if (bad == 0) "ALL PASSED" else "$bad FAILED"); exitProcess(bad)
}.start()
