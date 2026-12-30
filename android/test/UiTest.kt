// Presses every button of the real app code. Android itself is replaced by the small stand-ins in fake/,
// which insist on the same rules: views only from the main thread, one parent per view, valid positions.
import android.app.AlertDialog
import android.app.Dialog
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.PowerManager
import android.view.*
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.Spinner
import android.widget.TextView
import org.json.JSONObject
import photoframe.manager.*
import java.awt.AlphaComposite
import java.awt.Color
import java.awt.Font
import java.awt.Graphics2D
import java.awt.RenderingHints
import java.awt.image.BufferedImage
import java.io.File
import java.util.concurrent.CompletableFuture
import kotlin.system.exitProcess

var bad = 0
fun check(what: String, ok: Boolean, info: Any? = "") { println((if (ok) "PASS " else "FAIL ") + what + "  " + info); if (!ok) bad++ }
fun <T> ui(f: () -> T): T { val r = CompletableFuture<T>(); Handler(null).post { try { r.complete(f()) } catch (e: Throwable) { r.completeExceptionally(e) } }; return r.get() }
fun until(what: String, secs: Int = 20, f: () -> Boolean): Boolean { val e = System.nanoTime() + secs * 1_000_000_000L; while (System.nanoTime() < e) { if (ui(f)) return true; Thread.sleep(100) }; check("$what (timed out)", false, Dialog.open.map { "${it.title} ${it.message}" }); return false }
fun all(v: View?): List<View> = if (v == null) listOf() else listOf(v) + if (v is ViewGroup) v.kids.flatMap { all(it) } else listOf()
fun top(): AlertDialog = Dialog.open.last()
fun press(t: String) { ui { val d = top(); d.b.first { it != null && it.text == t }.let { it.click.onClick(it) } } }
fun pick(t: String) { ui { val d = top(); val i = d.items.indexOfFirst { it.toString().startsWith(t) }; d.dismiss(); d.itemsL.onClick(d, i) } }
fun edits() = all(top().view).filterIsInstance<EditText>()
/** The input that follows a caption in a form. */
fun field(caption: String, nth: Int = 0): View { val l = all(top().view); val at = l.withIndex().filter { it.value is TextView && it.value !is EditText && (it.value as TextView).text.toString() == caption }[nth].index; return l.drop(at + 1).first { it is EditText || it is Spinner } }
fun type(caption: String, s: String, nth: Int = 0) = ui { (field(caption, nth) as EditText).setText(s) }
fun choose(caption: String, i: Int) = ui { (field(caption) as Spinner).setSelection(i) }
class M(val id: Int, val t: String) : MenuItem { override fun getItemId() = id; override fun setShowAsAction(a: Int) {} }
class TestMenu : Menu { val l = ArrayList<M>(); override fun add(g: Int, id: Int, o: Int, t: CharSequence): MenuItem = M(id, t.toString()).also { l += it } }

fun call(a: MainActivity, n: String, vararg p: Any?) { val m = a.javaClass.declaredMethods.first { it.name == n && it.parameterCount == p.size && !it.isBridge }; m.isAccessible = true; ui { m.invoke(a, *p) } }
fun list(a: MainActivity) = all(a.content).filterIsInstance<ListView>()[0]
fun rows(a: MainActivity) = ui { val l = list(a); (0 until l.a.count).map { all(l.a.getView(it, null, l)).filter { v -> v !is ViewGroup && v.vis == 0 }.map { v -> if (v is TextView) v.text.toString() else v.desc.toString() } } }
fun menu(a: MainActivity, t: String) = ui { val m = TestMenu(); a.onCreateOptionsMenu(m); a.onOptionsItemSelected(m.l.first { it.t.startsWith(t) }) }
fun tap(a: MainActivity, name: String) = ui { val l = list(a); l.ic.onItemClick(l, null, (0 until l.a.count).first { (l.a.getItem(it) as Frame).name == name }, 0) }
fun hold(a: MainActivity, name: String) = ui { val l = list(a); l.lc.onItemLongClick(l, null, (0 until l.a.count).first { (l.a.getItem(it) as Frame).name == name }, 0) }
fun config(name: String) = Fleet.frames.values.first { it.name == name }.open(Fleet.key!!).use { it.command("get_config") as JSONObject }

// ---- a rough picture of the screen, for judging the layout
const val DP = 2.5f
val g0 = BufferedImage(1, 1, 1).createGraphics()!!
fun font(t: TextView) = Font(if (t.face === android.graphics.Typeface.MONOSPACE) "DejaVu Sans Mono" else "Open Sans", if (t.face === android.graphics.Typeface.DEFAULT_BOLD) Font.BOLD else 0, (t.size * DP).toInt())
fun lines(t: TextView, w: Int): List<String> { val fm = g0.getFontMetrics(font(t)); return (t.text.toString().ifEmpty { t.hint?.toString() ?: "" }).split("\n").flatMap { p -> val o = arrayListOf(""); for (x in p.split(" ")) { val n = if (o.last() == "") x else o.last() + " " + x; if (fm.stringWidth(n) <= w || o.last() == "") o[o.size - 1] = n else o += x }; o }.let { if (t.single) it.take(1) else it } }
fun height(v: View, w: Int): Int { if (v.vis == 8) return 0; val iw = w - v.pad[0] - v.pad[2]; val lp = v.lp?.height ?: -2; if (lp > 0) return lp
    return v.pad[1] + v.pad[3] + when (v) { is Spinner -> height(v.a.getView(v.sel, null, v), iw); is ListView -> (0 until v.a.count).sumOf { height(v.a.getView(it, null, v), iw) + 2 }
        is LinearLayout -> if (v.o == 1) v.kids.sumOf { height(it, iw) } else widths(v, iw).let { ws -> v.kids.indices.maxOfOrNull { height(v.kids[it], ws[it]) } ?: 0 }
        is ViewGroup -> v.kids.sumOf { height(it, iw) }; is TextView -> maxOf(v.minH, (lines(v, iw).size * v.size * DP * 1.35f).toInt()) + if (v is EditText || v is Button) 35 else 0; else -> 0 } }
fun widths(v: LinearLayout, w: Int): List<Int> { val fixed = v.kids.map { k -> val m = k.lp as? ViewGroup.MarginLayoutParams; if (k.vis == 8) 0 else if ((k.lp?.width ?: -2) > 0) k.lp.width + (m?.rightMargin ?: 0) else if (((k.lp as? LinearLayout.LayoutParams)?.weight ?: 0f) > 0) -1 else if (k is TextView) g0.getFontMetrics(font(k)).stringWidth(k.text.toString()) + 90 else w }
    val rest = w - fixed.filter { it > 0 }.sum(); return fixed.map { if (it < 0) rest / fixed.count { f -> f < 0 } else it } }
fun draw(g: Graphics2D, v: View, x: Int, y: Int, w: Int) { if (v.vis == 8) return; val h = height(v, w); val old = g.composite; if (v.alpha < 1) g.composite = AlphaComposite.getInstance(3, v.alpha)
    if (v.bgColor != 0) { g.color = Color(v.bgColor, true); g.fillRect(x, y, w, h) }
    (v.bg as? android.graphics.drawable.GradientDrawable)?.let { g.color = Color(it.color, true); val t = (v.lp as? ViewGroup.MarginLayoutParams)?.topMargin ?: 0; g.fillOval(x, y + t, v.lp.width, v.lp.height) }
    if (v is Button) { g.color = Color(0xD6D7D7); g.fillRoundRect(x + 8, y + 10, w - 16, h - 20, 8, 8) }
    var cy = y + v.pad[1]; val ix = x + v.pad[0]; val iw = w - v.pad[0] - v.pad[2]
    when (v) { is Spinner -> { draw(g, v.a.getView(v.sel, null, v), ix, cy, iw - 40); g.color = Color.GRAY; g.fillPolygon(intArrayOf(ix + iw - 35, ix + iw - 11, ix + iw - 23), intArrayOf(cy + h / 2 - 6, cy + h / 2 - 6, cy + h / 2 + 7), 3) }
        is ListView -> for (i in 0 until v.a.count) { val r = v.a.getView(i, null, v); draw(g, r, ix, cy, iw); cy += height(r, iw); g.color = Color(0xDDDDDD); g.fillRect(ix, cy, iw, 2); cy += 2 }
        is LinearLayout -> if (v.o == 1) for (k in v.kids) { draw(g, k, ix, cy, iw); cy += height(k, iw) } else { var cx = ix; widths(v, iw).forEachIndexed { i, kw -> draw(g, v.kids[i], cx, cy, kw); cx += kw } }
        is ViewGroup -> for (k in v.kids) { draw(g, k, ix, cy, iw); cy += height(k, iw) }
        is TextView -> { g.font = font(v); g.color = if (v.text.isEmpty()) Color.GRAY else Color(0x202020); var b = cy + (v.size * DP * 1.05f).toInt() + if (v is EditText || v is Button) 14 else 0
            for (l in lines(v, iw)) { val s = if (v.type and 128 != 0 && v.type and 16 == 0 && v is EditText) "•".repeat(l.length) else l; g.drawString(s, if (v is Button) ix + (iw - g.fontMetrics.stringWidth(s)) / 2 else ix, b); b += (v.size * DP * 1.35f).toInt() }
            if (v is EditText) { g.color = Color.GRAY; g.fillRect(ix, y + h - 14, iw, 2) } } }
    g.composite = old }
fun shot(name: String, a: MainActivity, dialog: Boolean = false) = ui { val w = 1080; val d = if (dialog) top() else null; val body: View = d?.view ?: a.content
    val h = height(body, w).coerceIn(300, 5000) + 330; val i = BufferedImage(w, h, 1); val g = i.createGraphics(); g.setRenderingHint(RenderingHints.KEY_TEXT_ANTIALIASING, RenderingHints.VALUE_TEXT_ANTIALIAS_ON); g.setRenderingHint(RenderingHints.KEY_ANTIALIASING, RenderingHints.VALUE_ANTIALIAS_ON)
    g.color = Color(0xFAFAFA); g.fillRect(0, 0, w, h); if (d == null) { g.color = Color(0x1F5F78); g.fillRect(0, 0, w, 140) }; g.color = if (d == null) Color.WHITE else Color.BLACK; g.font = Font("Open Sans", 1, 50); g.drawString(d?.title?.toString() ?: "Photo Frames     ADD PHOTOS   SEARCH  ⋮", 45, 90)
    draw(g, body, 0, 140, w); d?.let { g.color = Color(0x1F5F78); g.font = Font("Open Sans", 1, 36); g.drawString(listOfNotNull(it.bt[1], it.bt[0]).joinToString("        ") { b -> b.toString().uppercase() }, 620, h - 60) }
    javax.imageio.ImageIO.write(i, "png", File("/tmp/ui-$name.png")) }

fun main(args: Array<String>) = Thread {
    System.setProperty("java.awt.headless", "true")
    java.security.Security.addProvider(android.security.keystore.FakeKeyStore())
    try { run(args[0]) } catch (e: Throwable) { e.printStackTrace(); bad++ }
    if (Handler.crash != null) { println("FAIL the app crashed: ${Handler.crash}"); bad++ }
    println(if (bad == 0) "ALL PASSED" else "$bad FAILED"); exitProcess(bad)
}.start()

fun run(pfu: String) {
    Release.api = "http://127.0.0.1:1/" // not the real GitHub
    var a = ui { MainActivity() }
    call(a, "onCreate", null); call(a, "onStart")
    check("first start asks for the fleet password", top().title == "Fleet password")
    ui { edits()[0].setText("short") }; press("Continue"); check("too short is refused, form stays", "8 characters" in top().message && Dialog.open.size == 2); press("OK")
    ui { edits()[0].setText("test fleet") }; press("Continue")
    until("frames found") { Fleet.frames.size == 10 && Fleet.frames.values.all { it.status != null } }
    until("rows drawn") { list(a).a.count == 10 }
    var r = rows(a); check("ten frames in order of name", r.map { it[1] } == r.map { it[1] }.sorted(), r[0]); shot("list", a)
    check("password is not stored readable", Context.PREFS["all"]!!.let { "test" !in it && it.length > 60 })

    tap(a, "Study"); check("tapping offers the actions", top().items.size == 7, top().items.toList()); pick("Settings")
    until("settings form") { Dialog.open.isNotEmpty() && top().title == "Settings of Study" }; shot("settings", a, true)
    type("Longest time (seconds)", ""); press("Save"); check("empty number refused", "whole numbers" in top().message); press("OK")
    choose("Caption", 1); type("Longest time (seconds)", "77"); type("User name", "Jäger"); press("Save"); Thread.sleep(800)
    check("one frame changed", config("Study").let { it.getInt("refresh_max") == 77 && it.getString("caption") == "date" && it.getJSONObject("nas").getString("username") == "Jäger" }); check("others not", config("Hall").getInt("refresh_max") == 40)
    tap(a, "Study"); pick("Settings"); until("form again") { Dialog.open.isNotEmpty() }; type("Shortest time (seconds)", "9999"); press("Save"); until("frame's own refusal is shown") { Dialog.open.isNotEmpty() && "refresh times" in top().message }; check("frame's own refusal is shown", true, top().message); press("OK")

    val g = Fleet.frames.values.first { it.name == "Hall" }; val was = g.status; g.status = JSONObject(was.toString()).put("paused", true); check("pause is shown, frame stays healthy", g.statusText().startsWith("Paused by touch") && g.problems().none { "aused" in it }); g.status = was

    for (n in listOf("Study", "Hall", "Snug")) hold(a, n)
    val bar = all(a.content).filterIsInstance<Button>()[0]; check("holding selects several", ui { bar.parent.vis == 0 && bar.text == "Actions for 3 frames" }); shot("selected", a)
    ui { bar.click.onClick(bar) }; check("no log for several", top().items.size == 6); pick("Settings"); until("multi form") { Dialog.open.isNotEmpty() && "3 frames" in top().title }; shot("multi", a, true)
    check("differing values are marked, no name field", ui { (field("Orientation") as Spinner).a.getItem(0).toString() == "(different values)" && (field("Longest time (seconds)") as EditText).hint == "(different values)" && all(top().view).none { it is TextView && it.text == "Name" } })
    val four = listOf("Study", "Hall", "Snug", "Lounge"); val before = four.map { config(it) }
    type("Shortest time (seconds)", "25"); press("Save"); Thread.sleep(900)
    check("only the changed field reaches the three", four.withIndex().all { (i, n) -> config(n).toString() == before[i].apply { if (i < 3) put("refresh_min", 25) }.toString() })
    for (x in listOf("Show name on frame", "Next photo", "Copy photos now")) { ui { bar.click.onClick(bar) }; pick(x); Thread.sleep(700); check(x, Dialog.open.isEmpty(), Dialog.open.map { it.message }) }
    ui { bar.click.onClick(bar) }; pick("Restart"); check("restart asks first", top().message == "Restart 3 frames?"); press("Cancel")
    call(a, "onBackPressed"); check("back clears the selection, not the app", ui { bar.parent.vis == 8 } && !a.finished)

    tap(a, "Office"); pick("Log"); until("log") { Dialog.open.isNotEmpty() }; check("log", all(top().view).any { it is TextView && it.text.startsWith("Photo frame report") }); press("Share"); check("log can be shared", (a.started.last().x["i"] as Intent).x.values.any { "report" in it.toString() })
    menu(a, "Sort by"); pick("Address"); check("by address", rows(a)[9][3].contains("10.99.0.10")); menu(a, "Sort by"); check("arrow", top().items.any { it.toString() == "Address  ▲" }); pick("Address"); check("reversed", rows(a)[0][3].contains("10.99.0.10"))
    menu(a, "Networks"); ui { edits()[0].setText("10.1") }; press("Search"); check("bad network refused", "not an address" in top().message); press("OK"); ui { edits()[0].setText("10.99.0.0/28") }; press("Search"); Thread.sleep(3500); check("search over a network", Fleet.frames.size == 10)

    menu(a, "Prepare SD"); shot("card", a, true); choose("Orientation", 1); Thread.sleep(200); check("folder follows the orientation", ui { (field("Folder") as EditText).text.toString() } == """\\10.10.1.254\photoframe\portrait""")
    press("Next"); check("Wi-Fi name is required", "Wi-Fi network name" in top().message); press("OK")
    type("Network name (SSID)", "Home-PF"); type("Password", "geheim, \"x\\ä", 1); type("User name", "frames"); type("Password", "nas,pw", 0); press("Next")
    val i = a.started.last(); check("asks where to save", i.action.endsWith("CREATE_DOCUMENT") && i.x["android.intent.extra.TITLE"] == "frame-setup.json" && Dialog.open.isEmpty())
    fun result(req: Int, f: File, id: String) = call(a, "onActivityResult", req, -1, Intent().apply { data = Uri().apply { file = f; this.id = id } })
    val card = File("/tmp/ui-card").apply { deleteRecursively(); mkdirs() }.resolve("frame-setup.json"); card.writeText("x".repeat(5000)) // an older, longer file
    result(2, card, "1A2B-3C4D:frame-setup.json"); until("card message") { Dialog.open.isNotEmpty() }; check("card written", "\"Frame 1\" is ready" in top().message); press("OK")
    check("no caption on the card: an older image would refuse it", "caption" !in card.readText())
    check("file is complete and nothing else", JSONObject(card.readText()).let { it.getJSONObject("wifi").getString("password") == "geheim, \"x\\ä" && it.getString("fleet_key").length == 64 && it.getString("orientation") == "portrait" && it.get("flip") == false && it.get("refresh_min") == 20 })
    menu(a, "Prepare SD"); check("next card: name moves on, rest is remembered", ui { (field("Name") as EditText).text.toString() + (field("Network name (SSID)") as EditText).text } == "Frame 2Home-PF")
    press("Next"); Context.CR.savedName = "frame-setup (1).json"; result(2, card, "1A2B-3C4D:frame-setup (1).json"); until("name") { Dialog.open.isNotEmpty() }; check("renamed file is noticed", "will not find it" in top().message); press("OK"); Context.CR.savedName = "frame-setup.json"
    for (bad in listOf("primary:Download/frame-setup.json", "1A2B-3C4D:overlays/frame-setup.json")) { menu(a, "Prepare SD"); press("Next"); result(2, card, bad); until("place") { Dialog.open.isNotEmpty() }; check("wrong place is noticed", "wrong place" in top().message, bad); press("OK") }

    photosTest(a, ::result)
    updateTest(a, pfu)

    val b = Bundle(); hold(a, "Hall"); hold(a, "Den".let { "Stairs" }); call(a, "onSaveInstanceState", b); call(a, "onStop"); val a2 = ui { MainActivity() }; call(a2, "onCreate", b); call(a2, "onStart"); a = a2
    check("reopened: list, selection and password are still there", rows(a).size == 10 && Dialog.open.isEmpty() && all(a.content).filterIsInstance<Button>()[0].text == "Actions for 2 frames")
    val bar2 = all(a.content).filterIsInstance<Button>()[0]
    ui { bar2.click.onClick(bar2) }; pick("Install update"); check("asks for the file", a.started.last().action.endsWith("OPEN_DOCUMENT"))
    result(1, card, "x"); until("wrong file") { Dialog.open.isNotEmpty() }; check("wrong file refused", "not a photo frame update" in top().message); press("OK")
    result(1, File(pfu), "x"); until("confirm") { Dialog.open.isNotEmpty() }; check("confirms version and number", "version 1.0.2 on 2 frames" in top().message); press("Install")
    until("rollout ends") { Dialog.open.isNotEmpty() && !Fleet.rolling }; check("stops at the first failure", "remaining frames were not changed" in top().message, top().message.toString().replace("\n", " ")); press("OK")
    check("screen may sleep again, wake lock returned", a.w.flags == 0 && PowerManager.held == 0 && Fleet.frames.values.none { it.busy != null })

    ProcessBuilder("sh", "-c", "ip netns pids f3 | xargs kill -9").start().waitFor()
    until("switched-off frame turns red", 30) { Fleet.frames.values.first { it.name == "Lounge" }.health == Health.UNREACHABLE }; menu(a, "Sort by"); pick("Status")
    Thread.sleep(300); check("red first, with reason", rows(a)[0].let { it[0] == "Not reachable" && it[1] == "Lounge" && "switched off" in it[2] }, rows(a)[0]); shot("status", a)
    menu(a, "Fleet password"); ui { edits()[0].setText("something else") }; press("Save"); until("other password", 25) { Fleet.frames.values.count { !it.keyOk } == 9 }; check("wrong fleet password shows", rows(a).count { "different fleet password" in it[2] } == 9)
}

fun jpeg(w: Int, h: Int, turn: Int = 0): File { // `turn` is the EXIF orientation, as phones write it
    val o = java.io.ByteArrayOutputStream(); javax.imageio.ImageIO.write(BufferedImage(w, h, 1).also { it.setRGB(0, 0, kotlin.random.Random.nextInt()); for (x in 0 until w) it.setRGB(x, h / 2, kotlin.random.Random.nextInt()) }, "jpg", o); val j = o.toByteArray()
    val exif = "Exif\u0000\u0000MM\u0000*\u0000\u0000\u0000\u0008\u0000\u0001\u0001\u0012\u0000\u0003\u0000\u0000\u0000\u0001\u0000".toByteArray(Charsets.ISO_8859_1) + byteArrayOf(turn.toByte(), 0, 0, 0, 0, 0, 0)
    return File.createTempFile("pfui", ".src").apply { writeBytes(j.copyOf(2) + (if (turn == 0) byteArrayOf() else byteArrayOf(-1, 0xE1.toByte(), 0, (exif.size + 2).toByte()) + exif) + j.copyOfRange(2, j.size)) } }
fun uri(f: File, n: String) = Uri().apply { file = f; name = n }
fun waitingLine(a: MainActivity) = ui { val l = all(a.content).filterIsInstance<TextView>()[1]; if (l.vis == 0) l.text.toString() else "" }

fun photosTest(a: MainActivity, result: (Int, File, String) -> Unit) {
    val nas = File("/tmp/nasdir"); fun on(d: String) = File(nas, d).list()!!.filter { !it.startsWith(".") }.sorted()
    val lots = File("/tmp/ui-files/outbox")
    menu(a, "Add photos"); check("first asks where the NAS is", top().title == "NAS for photos"); shot("nas", a, true)
    type("Folder for landscape photos", "\\\\127.0.0.1\\photoframe\\landscape"); type("Folder for portrait photos", "//127.0.0.1/photoframe/portrait"); type("User name", "phone"); type("Password", "wrong one"); press("Save")
    until("refused") { all(top().view).any { it is TextView && "refused the user name" in it.text } }; check("wrong NAS password is noticed at once", Dialog.open.size == 1)
    type("Password", "schön geheim"); press("Save"); until("picker opens") { Dialog.open.isEmpty() }
    val g = a.started.last(); check("then opens the photo picker, several allowed", g.action.endsWith("GET_CONTENT") && g.type == "image/*" && g.x["android.intent.extra.ALLOW_MULTIPLE"] == true)
    check("NAS password is not stored readable", Context.PREFS["all"]!!.let { "geheim" !in it && "phone" !in it })
    val text = File("/tmp/ui-text").apply { writeText("hello, not a photo") }; val broken = File("/tmp/ui-broken").apply { writeBytes(byteArrayOf(-1, -40, -1, 1, 2, 3, 4, 5, 6, 7, 8, 9, 1, 2, 3, 4)) }
    fun pickedPhotos(vararg u: Uri) = Intent().apply { clip = android.content.ClipData().apply { l.addAll(u) } }
    call(a, "onActivityResult", 3, -1, pickedPhotos(uri(jpeg(400, 300), "IMG_1.jpg"), uri(jpeg(300, 400), "IMG_2.jpg"), uri(jpeg(400, 300, 6), "turned"), uri(text, "note.jpg"), uri(broken, "broken.jpg"), uri(File("/tmp/not there"), "gone.jpg")))
    until("photo form") { Dialog.open.isNotEmpty() }; shot("photos", a, true)
    check("sorted by shape, EXIF rotation included", top().title == "Add 3 photos" && ui { (field("Show on") as Spinner).a.getItem(0).toString() } == "By shape: 1 landscape, 2 portrait")
    val out = ui { all(top().view).filterIsInstance<TextView>().first { "Left out" in it.text }.text.toString() }; check("unsuitable files are named", listOf("note.jpg: not a photo", "broken.jpg: damaged", "gone.jpg: could not be opened").all { it in out }, out.replace("\n", " | "))
    val syncs = config("Hall"); press("Add"); until("sent") { Dialog.open.isNotEmpty() }
    check("sent to the right folders", top().message == "3 photos copied to the NAS. The frames will fetch them shortly." && on("landscape") == listOf("IMG_1.jpg") && on("portrait") == listOf("IMG_2.jpg", "turned.jpg"), "${top().message} ${on("landscape")} ${on("portrait")}"); press("OK")
    Thread.sleep(300); check("nothing kept on the phone, nothing planned", lots.list()!!.isEmpty() && !File("/tmp/ui-files/picked").exists() && Context.JOBS.l.isEmpty() && waitingLine(a) == "" && PowerManager.held == 0)

    call(a, "onActivityResult", 3, -1, pickedPhotos(uri(jpeg(40, 30), "a.jpg"))); until("form") { Dialog.open.isNotEmpty() }; press("Cancel"); Thread.sleep(300); check("Cancel sends nothing", on("landscape").size == 1 && lots.list()!!.isEmpty() && !File("/tmp/ui-files/picked").exists())

    ProcessBuilder("pkill", "-9", "smbd").start().waitFor()
    val same = jpeg(40, 30); val share = Intent("android.intent.action.SEND_MULTIPLE").apply { x["android.intent.extra.STREAM"] = arrayListOf(uri(same, "x.jpg"), uri(jpeg(30, 40), "y.jpg")) }
    call(a, "onNewIntent", share); until("shared") { Dialog.open.isNotEmpty() }; check("shared from the gallery", top().title == "Add 2 photos"); ui { (field("Show on") as Spinner).setSelection(1) }; press("Add"); until("off") { Dialog.open.isNotEmpty() }
    check("NAS off: says so and keeps them", "does not answer" in top().message && "2 photos waiting" in top().message, top().message.toString().replace("\n", " ")); press("OK"); shot("waiting", a)
    check("line above the list, job planned for Wi-Fi", waitingLine(a).startsWith("2 photos waiting") && Context.JOBS.l.single().let { it.net == 2 && it.kept && it.every == 900000L }, waitingLine(a))
    val job = UploadJob(); val p = android.app.job.JobParameters(); check("job while still off", ui { job.onStartJob(p) }); until("job ends") { job.finished == 1 }; check("still waiting, planned once", lots.list()!!.size == 4 && Context.JOBS.l.size == 1)
    ProcessBuilder("test/nas.sh", "/tmp/nasdir", "SMB3").start().waitFor(); Thread.sleep(1500)
    call(a, "onStop"); ui { job.onStartJob(p) }; until("job ends") { job.finished == 2 }; call(a, "onStart")
    check("NAS back: sent in the background, all to landscape as chosen", on("landscape") == listOf("IMG_1.jpg", "x.jpg", "y.jpg") && Context.JOBS.l.isEmpty() && lots.list()!!.isEmpty() && Dialog.open.isEmpty() && waitingLine(a) == ""); check("nothing to do is no job", !ui { job.onStartJob(p) })
    call(a, "onNewIntent", Intent("android.intent.action.SEND").apply { x["android.intent.extra.STREAM"] = uri(same, "x.jpg") }); until("again") { Dialog.open.isNotEmpty() }; press("Add"); until("known") { Dialog.open.isNotEmpty() }; check("same photo twice", top().message == "1 photo already there." && on("landscape").size == 3, top().message); press("OK")

    ProcessBuilder("pkill", "-9", "smbd").start().waitFor(); call(a, "onNewIntent", Intent("android.intent.action.SEND").apply { x["android.intent.extra.STREAM"] = uri(jpeg(9, 9), "z.jpg") }); until("form") { Dialog.open.isNotEmpty() }; press("Add"); until("off") { Dialog.open.isNotEmpty() }; press("OK")
    ui { all(a.content).filterIsInstance<TextView>()[1].let { it.click.onClick(it) } }; pick("Do not send"); press("Remove"); check("waiting photos can be dropped", lots.list()!!.isEmpty() && Context.JOBS.l.isEmpty() && waitingLine(a) == "")
}

/** New versions, with a small local server in the place of GitHub. */
fun updateTest(a: MainActivity, pfu: String) {
    val web = java.util.concurrent.ConcurrentHashMap<String, ByteArray>(); val root: String
    com.sun.net.httpserver.HttpServer.create(java.net.InetSocketAddress("127.0.0.1", 0), 0).apply { root = "http://127.0.0.1:${address.port}/"; createContext("/") { x -> val b = web[x.requestURI.path]; x.sendResponseHeaders(if (b == null) 404 else 200, if (b == null) -1L else b.size.toLong()); b?.let { x.responseBody.write(it) }; x.close() }; start() }
    fun sum(b: ByteArray) = Crypto.hex(java.security.MessageDigest.getInstance("SHA-256").digest(b))
    fun publish(v: String, files: Map<String, ByteArray>, extra: String = "") { web["/latest"] = ("{\"tag_name\":\"v$v\"$extra,\"assets\":[" + files.map { (n, b) -> web["/dl/$n"] = b; "{\"name\":\"$n\",\"size\":${b.size},\"digest\":\"sha256:${sum(b)}\",\"browser_download_url\":\"${root}dl/$n\"}" }.joinToString(",") + "]}").toByteArray() }
    fun text(i: Int): String { val l = all(a.content).filterIsInstance<TextView>()[1 + i]; return if (l.vis == 0) l.text.toString() else "" } // inside "until"
    fun label(i: Int) = ui { text(i) }
    fun tapLabel(i: Int) = ui { all(a.content).filterIsInstance<TextView>()[1 + i].let { it.click.onClick(it) } }
    fun byHand() { menu(a, "Check for updates") }
    for ((x, y) in listOf("1.3.0" to "1.2.9", "1.10.0" to "1.9.2", "1.3.0" to "1.3.0-beta", "v1.3.0" to "1.2.0", "0.0.1" to "dev")) check("$x is newer than $y", Release.newer(x, y) && !Release.newer(y, x)); check("same version", !Release.newer("1.3.0", "v1.3.0"))

    Release.api = root + "latest"; Release.files = root + "dl/"
    byHand(); until("nothing published") { Dialog.open.isNotEmpty() }; check("nothing published", "Nothing has been published" in top().message); press("OK")
    web["/latest"] = "<html>".toByteArray(); byHand(); until("nonsense") { Dialog.open.isNotEmpty() }; check("nonsense", "understood" in top().message); press("OK")
    val apk = ByteArray(200_000) { it.toByte() }; val good = File(pfu).readBytes() // says 1.0.2
    publish("9.0.0", mapOf("PhotoFrames.apk" to apk), ",\"prerelease\":true"); byHand(); until("test version") { Dialog.open.isNotEmpty() }; check("test version is ignored", "Nothing has been published" in top().message); press("OK")
    publish("1.2.0", mapOf("PhotoFrames.apk" to apk)); byHand(); until("current") { Dialog.open.isNotEmpty() }; check("app is up to date, no file for frames", "up to date" in top().message && label(1) == "", top().message); press("OK")

    // This app.
    publish("1.3.0", mapOf("PhotoFrames.apk" to apk)); byHand(); until("offer") { text(1) != "" }; check("offers its own update, quietly", label(1) == "Update this app to 1.3.0" && Dialog.open.isEmpty() && label(2) == "")
    web["/dl/PhotoFrames.apk"] = apk.copyOf().also { it[99]++ }; tapLabel(1); press("Update"); until("damaged") { Dialog.open.isNotEmpty() }; val inst = Context.PM.`in`; check("damaged download is not installed", "damaged" in top().message && inst.got == null); press("OK")
    web["/dl/PhotoFrames.apk"] = apk; tapLabel(1); press("Update"); until("handed over") { inst.answer != null }
    check("handed to Android, asking for no second question", inst.got.contentEquals(apk) && inst.params.name == "photoframe.manager" && inst.params.action == 2 && inst.answer.i.to == InstallAnswer::class.java && android.app.PendingIntent.flags and 0x02000000 != 0); check("says so", label(1) == "Updating this app...")
    val n = a.started.size; val confirm = Intent("confirm"); ui { InstallAnswer().onReceive(a, Intent().put("android.content.pm.extra.STATUS", -1).put("android.intent.extra.INTENT", confirm)) }; check("Android's own question is shown", a.started.size == n + 1 && a.started.last() === confirm)
    ui { InstallAnswer().onReceive(a, Intent().put("android.content.pm.extra.STATUS", 3)) }; check("cancelled: no fuss, still on offer", Dialog.open.isEmpty() && label(1) == "Update this app to 1.3.0")
    ui { InstallAnswer().onReceive(a, Intent().put("android.content.pm.extra.STATUS", 2)) }; check("blocked", "Auto Blocker" in top().message); press("OK")
    Context.PM.info.versionName = "1.3.0"; ui { a.redraw() }; check("new version no longer offers itself", label(1) == "")

    // The frames. They are simulated and refuse updates ("not running on a frame"), so pretend otherwise for the list.
    call(a, "onStop"); ui { Fleet.screen = a }
    val fs = Fleet.frames.values.sortedBy { it.name }; val was = fs.map { it.status to it.version }
    fs.forEachIndexed { i, f -> f.status = JSONObject(f.status.toString()).put("update_blocked", JSONObject.NULL).put("last_update", JSONObject.NULL); f.version = "1.2.0"; if (i == 0) f.status = f.status!!.put("power_dips", 2).put("power_last_secs", 50); if (i == 1) f.version = "1.3.0"; if (i == 2) f.version = "1.4.0"; if (i == 3) f.note = "off"; if (i == 4) f.status = f.status!!.put("update_blocked", "bootloader") }
    check("low power is yellow", fs[0].health == Health.UNHEALTHY && "Low power: the supply voltage dropped 2 times" in fs[0].statusText(), fs[0].statusText())
    publish("1.3.0", mapOf("PhotoFrames.apk" to apk, "photoframe-1.3.0.pfu" to good)); byHand(); until("frames offer") { text(2) != "" }; check("offers the frames that are behind", label(2) == "Update 6 frames to 1.3.0", label(2)); shot("offers", a)
    val first = rows(a).map { x -> fs.first { it.name == x[1] } }.first { it.version == "1.2.0" && it !in listOf(fs[0], fs[3], fs[4]) }.name
    Context.NET.metered = true; tapLabel(2); val m = top().message.toString(); shot("update-all", a, true)
    check("a frame short of power does not go first, the others are explained", "\"$first\" goes first" in m && "fail: ${fs[0].name}." in m && "${fs[3].name}: not reachable" in m && "${fs[4].name}: bootloader" in m && "cost money" in m && fs[1].name !in m, m.replace("\n", " | ")); Context.NET.metered = false
    press("Update"); until("wrong contents") { Dialog.open.isNotEmpty() }; check("file with another version inside is refused", "does not hold version 1.3.0" in top().message && !Fleet.rolling); press("OK")
    val h = """{"version":"1.3.0"}""".toByteArray(); publish("1.3.0", mapOf("photoframe-1.3.0.pfu" to "PFUPDATE".toByteArray() + byteArrayOf(0, 0, 0, h.size.toByte()) + h + ByteArray(1000))); byHand(); until("again") { text(2) != "" && !Dialog.open.any() }; Thread.sleep(500); tapLabel(2); press("Update")
    until("rollout ends") { Dialog.open.isNotEmpty() && !Fleet.rolling }; check("reaches the first frame and stops when it refuses", top().message.startsWith("$first: ") && "remaining frames were not changed" in top().message, top().message.toString().replace("\n", " | ")); press("OK")
    fs.forEachIndexed { i, f -> f.status = was[i].first; f.version = was[i].second; f.note = "" }; Fleet.latest = null; call(a, "onStart")
}
