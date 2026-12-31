package photoframe.manager

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.provider.OpenableColumns
import android.text.InputType
import android.view.Gravity
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.view.ViewGroup
import android.view.WindowManager
import android.widget.BaseAdapter
import android.widget.Button
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.TextView
import org.json.JSONArray
import org.json.JSONObject
import java.io.IOException
import java.util.concurrent.Executors

/** Survives the screen being closed and reopened, so an update keeps running and the list stays filled. */
object Fleet {
    val frames = LinkedHashMap<String, Frame>()
    @Volatile var key: ByteArray? = null
    var rolling = false
    /** The latest published version, once GitHub has answered. */
    var latest: Release? = null
    var asked = 0L
    val background = Executors.newCachedThreadPool()!!
    val main = Handler(Looper.getMainLooper())
    /** The visible screen, if any. */
    var screen: MainActivity? = null
}

class MainActivity : Activity() {
    private lateinit var store: Store
    private lateinit var state: TextView
    private lateinit var waiting: TextView
    private lateinit var offerApp: TextView
    private lateinit var offerFrames: TextView
    private lateinit var bar: LinearLayout
    private lateinit var barButton: Button
    private val rows = Rows()
    private lateinit var overview: Overview
    private var shown = listOf<Frame>()
    private val selected = LinkedHashSet<String>()
    private var searching = false
    private var polling = false
    private var picking = false
    private var asking = false
    /** This app is being replaced. */
    var updating = false
    private var updateFor = listOf<String>()
    private var cardText: String? = null
    /** Photos shared with this app before it was set up. */
    private var shared = listOf<Uri>()
    private val tick = object : Runnable {
        override fun run() { poll(); if (System.currentTimeMillis() - Fleet.asked > 4 * 3600_000L) checkReleases(byHand = false); Fleet.main.postDelayed(this, 5000) }
    }

    // ------------------------------------------------------------ screen

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        store = Store(this)
        val list = ListView(this).apply {
            overview = Overview(context) { if (selected.isEmpty()) actions(listOf(it)) else toggle(it) }
            addHeaderView(overview.view, null, false)
            adapter = rows
            divider = null
            setSelector(android.graphics.drawable.ColorDrawable(0)) // the cards show the touch themselves
            // The overview above the first frame counts as a row.
            setOnItemClickListener { l, _, i, _ -> (l.getItemAtPosition(i) as? Frame)?.let { if (selected.isEmpty()) actions(listOf(it)) else toggle(it) } }
            setOnItemLongClickListener { l, _, i, _ -> (l.getItemAtPosition(i) as? Frame)?.let { toggle(it) }; true }
        }
        state = label("", faint = true).apply { setPadding(dp(16), dp(2), dp(16), dp(12)) }
        waiting = label("", 15f).apply { setPadding(dp(16), dp(12), dp(16), dp(12)); background = tappable(Look.CARD, 14, Look.WARN); setOnClickListener { waitingPhotos() } }
        fun offer(then: () -> Unit) = label("", 15f, bold = true).apply { setPadding(dp(16), dp(12), dp(16), dp(12)); gravity = Gravity.CENTER; background = tappable(Look.ACCENT, 24); setOnClickListener { then() } }
        offerApp = offer { updateApp() }
        offerFrames = offer { updateAll() }
        barButton = Button(this).apply { background = tappable(Look.ACCENT, 24); setOnClickListener { actions(chosen()) } }
        bar = LinearLayout(this).apply {
            setPadding(dp(12), dp(8), dp(12), dp(8))
            addView(barButton, LinearLayout.LayoutParams(0, WRAP, 1f))
            addView(Button(this@MainActivity).apply { text = "Clear"; setOnClickListener { selected.clear(); redraw() } }, LinearLayout.LayoutParams(WRAP, WRAP).apply { leftMargin = dp(8) })
            visibility = View.GONE
        }
        setContentView(column().apply {
            fitsSystemWindows = true
            addView(state)
            for (v in listOf(waiting, offerApp, offerFrames)) addView(v, LinearLayout.LayoutParams(MATCH, WRAP).apply { leftMargin = dp(12); rightMargin = dp(12); bottomMargin = dp(10) })
            addView(list, LinearLayout.LayoutParams(MATCH, 0, 1f))
            addView(bar, LinearLayout.LayoutParams(MATCH, WRAP))
            addView(navigation(Triple("Frames", "nav_frames", { selected.clear(); redraw(); list.setSelection(0) }), Triple("Add photos", "nav_photos", { newPhotos() }),
                Triple("SD card", "nav_card", { prepareCard() }), Triple("Updates", "nav_updates", { checkReleases(byHand = true) })), LinearLayout.LayoutParams(MATCH, WRAP))
        })
        saved?.getStringArrayList("selected")?.let { selected.addAll(it) }
        saved?.getStringArrayList("updateFor")?.let { updateFor = it }
        cardText = saved?.getString("card")
        // Android starts the app with the old request again when it is reopened from the list of recent apps.
        if (saved == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) shared = sharedPhotos(intent)
        if (store.password == "") askPassword(first = true)
        else if (Fleet.key == null) useKey() else if (Fleet.frames.isEmpty()) search() else state.text = "${Fleet.frames.size} frames"
        redraw()
        if (store.password != "") takeShared()
    }

    override fun onNewIntent(i: Intent) {
        super.onNewIntent(i)
        intent = i
        shared = sharedPhotos(i)
        if (store.password != "") takeShared()
    }

    override fun onSaveInstanceState(out: Bundle) {
        super.onSaveInstanceState(out)
        out.putStringArrayList("selected", ArrayList(selected))
        out.putStringArrayList("updateFor", ArrayList(updateFor))
        out.putString("card", cardText)
    }

    override fun onStart() { super.onStart(); Fleet.screen = this; Sender.start(this); redraw(); Fleet.main.post(tick) }
    override fun onStop() { super.onStop(); Fleet.main.removeCallbacks(tick); if (Fleet.screen === this) Fleet.screen = null }

    override fun onBackPressed() = when {
        selected.isNotEmpty() -> { selected.clear(); redraw() }
        Fleet.rolling -> ask("An update is being installed. Leave anyway? The frames stay safe, but Android may stop the app before the remaining ones are updated.", "Leave") { finish() }
        else -> super.onBackPressed()
    }

    override fun onCreateOptionsMenu(menu: Menu): Boolean {
        menu.add(0, 1, 0, "Search").setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
        menu.add(0, 2, 0, "Sort by...")
        menu.add(0, 3, 0, "Select all")
        menu.add(0, 4, 0, "Networks to search...")
        menu.add(0, 8, 0, "NAS for photos...")
        menu.add(0, 6, 0, "Fleet password...")
        return true
    }

    override fun onOptionsItemSelected(item: MenuItem): Boolean {
        when (item.itemId) {
            1 -> search()
            2 -> sortMenu()
            3 -> { shown.forEach { selected += it.id }; redraw() }
            4 -> askNetworks()
            6 -> askPassword(first = false)
            8 -> askNas()
            else -> return super.onOptionsItemSelected(item)
        }
        return true
    }

    private fun newPhotos() = if (store.nasLogin() == null) askNas { choosePhotos() } else choosePhotos()

    private inner class Rows : BaseAdapter() {
        override fun getCount() = shown.size
        override fun getItem(i: Int) = shown[i]
        override fun getItemId(i: Int) = i.toLong()

        override fun getView(i: Int, old: View?, parent: ViewGroup?): View {
            val v = old ?: row()
            val f = shown[i]
            @Suppress("UNCHECKED_CAST") val t = v.tag as Array<View>
            val health = f.health
            t[0].background = circle(Look.light(health))
            // For TalkBack, and for anyone who cannot tell the colours apart.
            t[0].contentDescription = Look.words(health)
            val s = f.status
            (t[1] as TextView).let { it.text = f.name; it.shape(f.orientation) }
            (t[2] as TextView).text = f.statusText()
            (t[3] as TextView).text = listOf(f.ip, f.version.let { if (it == "") "" else "Version $it" },
                s?.let { "${it.optInt("photos")} photos" } ?: "").filter { it != "" }.joinToString("  ·  ")
            val showing = s?.text("showing") ?: ""
            (t[4] as TextView).text = "Now showing $showing"
            t[4].visibility = if (showing == "" || health == Health.UNREACHABLE) View.GONE else View.VISIBLE
            // Only when it changes: a new background would cut the touch effect short.
            val on = f.id in selected
            if (t[6].tag != on) { t[6].tag = on; t[6].background = if (on) tappable(Look.RAISED, 14, Look.LIGHT) else tappable(Look.CARD) }
            t[5].alpha = if (health == Health.UNREACHABLE) 0.6f else 1f
            return v
        }

        private fun row(): View {
            val light = View(this@MainActivity)
            val name = label("", 17f, bold = true)
            val status = label("", 15f)
            val detail = label("", 13f, faint = true)
            val showing = label("", 13f, faint = true).apply { setSingleLine(true) }
            // Only as wide as the name, so that the picture after it stays close.
            val text = column().apply { addView(name, LinearLayout.LayoutParams(WRAP, WRAP)); listOf(status, detail, showing).forEach { addView(it) } }
            val card = LinearLayout(this@MainActivity).apply {
                setPadding(dp(14), dp(12), dp(14), dp(12))
                addView(light, LinearLayout.LayoutParams(dp(12), dp(12)).apply { topMargin = dp(6); rightMargin = dp(12) })
                addView(text, LinearLayout.LayoutParams(0, WRAP, 1f))
            }
            return column().apply {
                setPadding(dp(12), 0, dp(12), dp(10))
                addView(card, LinearLayout.LayoutParams(MATCH, WRAP))
                tag = arrayOf(light, name, status, detail, showing, text, card)
            }
        }
    }

    fun redraw() {
        shown = Order.sort(Fleet.frames.values, store.sortBy, store.descending)
        overview.show(shown)
        rows.notifyDataSetChanged()
        val n = if (Sender.running) 0 else Sender.box(this).count()
        waiting.visibility = if (Sender.running || n > 0) View.VISIBLE else View.GONE
        waiting.text = if (Sender.running) Sender.progress else "${photos(n)} waiting to be sent to the NAS" + (Sender.problem?.let { ". $it" } ?: "").let { if (it == "" || it.endsWith('.')) it else "$it." }
        val r = Fleet.latest
        val app = r?.app != null && Release.newer(r.version, SelfUpdate.version(this)) && !Fleet.rolling
        offerApp.visibility = if (app) View.VISIBLE else View.GONE
        offerApp.text = if (updating) "Updating this app..." else "Update this app to ${r?.version}"
        val behind = if (r?.frames == null || Fleet.rolling) listOf() else Release.behind(shown, r.version)
        offerFrames.visibility = if (behind.isEmpty()) View.GONE else View.VISIBLE
        offerFrames.text = "Update ${if (behind.size == 1) "1 frame" else "${behind.size} frames"} to ${r?.version}"
        bar.visibility = if (selected.isEmpty()) View.GONE else View.VISIBLE
        barButton.text = if (selected.size == 1) "Actions for 1 frame" else "Actions for ${selected.size} frames"
        // Installing takes minutes; a phone that falls asleep would cut the connection.
        if (Fleet.rolling) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    private fun toggle(f: Frame) { if (!selected.remove(f.id)) selected += f.id; redraw() }
    /** In the order of the list, which is also the order in which updates are installed. */
    private fun chosen() = shown.filter { it.id in selected }
    private fun names(f: List<Frame>) = if (f.size == 1) "\"${f[0].name}\"" else "${f.size} frames"

    // ------------------------------------------------------------ background work

    /** Run `work` off the main thread, then hand its result to `done` on it. */
    private fun <T> work(work: () -> T, done: MainActivity.(T) -> Unit) {
        Fleet.background.execute {
            val r = try { Result.success(work()) } catch (e: FrameException) { Result.failure(e) } catch (e: IOException) { Result.failure(e) }
            Fleet.main.post {
                val a = Fleet.screen ?: this
                r.fold({ a.done(it) }, { a.searching = false; a.message(it.message ?: "Something went wrong.") })
            }
        }
    }

    private fun useKey() {
        state.text = "Preparing..."
        val p = store.password
        work({ Crypto.fleetKey(p) }) { Fleet.key = it; search() }
    }

    private fun search() {
        val key = Fleet.key ?: return
        if (searching) return
        val others = try { Search.expand(store.networks) } catch (e: FrameException) { message(e.message!!); return }
        searching = true
        state.text = "Searching..."
        val known = Fleet.frames.values.map { it.ip }
        work({ Search.run(key, others + known) }) { found ->
            searching = false
            for (f in found) {
                val old = Fleet.frames[f.id]
                if (old == null) Fleet.frames[f.id] = f
                else { old.ip = f.ip; old.port = f.port; old.keyOk = f.keyOk }
            }
            state.text = when (val n = Fleet.frames.size) {
                0 -> "No frames found. Is the phone on your home Wi-Fi? If the frames are on another network (VLAN), add it under \"Networks to search\", for example 10.10.40.0/24."
                1 -> "1 frame found"
                else -> "$n frames found"
            } + if (Fleet.frames.isEmpty()) "" else ". Tap one for its actions, hold to select several."
            redraw(); poll()
        }
    }

    private fun poll() {
        val key = Fleet.key ?: return
        if (polling) return
        val due = Fleet.frames.values.filter { it.keyOk && it.busy == null }
        if (due.isEmpty()) return
        polling = true
        Fleet.background.execute {
            due.map { f -> Fleet.background.submit { f.poll(key) } }.forEach { it.get() }
            Fleet.main.post { polling = false; Fleet.screen?.redraw() }
        }
    }

    /** Do something with each frame at the same time and report the failures together. */
    private fun each(frames: List<Frame>, action: (Connection) -> Unit) {
        val key = Fleet.key ?: return
        work({
            frames.map { f ->
                f to Fleet.background.submit<String?> { try { f.open(key).use(action); null } catch (e: FrameException) { "${f.name}: ${e.message}" } }
            }.mapNotNull { it.second.get() }
        }) { bad -> if (bad.isNotEmpty()) message(bad.joinToString("\n")); poll() }
    }

    // ------------------------------------------------------------ actions

    private fun actions(frames: List<Frame>) {
        if (frames.isEmpty()) return
        val items = arrayListOf<Pair<String, () -> Unit>>(
            "Settings" to { settings(frames) },
            "Show name on frame" to { each(frames) { it.command("identify") } },
            "Next photo" to { each(frames) { it.command("next") } },
            "Copy photos now" to { each(frames) { it.command("sync") } },
            "Restart" to { ask("Restart ${names(frames)}?", "Restart") { each(frames) { it.command("reboot") } } },
            "Install update" to { chooseUpdate(frames) })
        if (frames.size == 1) items += "Log" to { log(frames[0]) }
        AlertDialog.Builder(this).setTitle(if (frames.size == 1) frames[0].name else names(frames))
            .apply { if (frames.size == 1) setCustomTitle(details(frames[0])) }
            .setItems(items.map { it.first }.toTypedArray()) { _, i -> items[i].second() }
            .setNegativeButton("Cancel", null).show()
    }

    private fun settings(frames: List<Frame>) {
        val key = Fleet.key ?: return
        work({ frames.map { f -> f.open(key).use { it.command("get_config") } as JSONObject } }) { cfg ->
            val initial = Fields.all.filter { f -> (f.key != "name" || frames.size == 1) && (f.key != "caption" || cfg.all { it.has("caption") }) }.associate { f ->
                f.key to if (f.secret) "" else cfg.map { Fields.read(it, f.key) }.distinct().singleOrNull()
            }
            val v = FieldsView(this, initial)
            v.view.addView(label("Passwords stay as they are unless you type a new one. If a frame cannot join a new Wi-Fi network, it goes back to the previous one.", faint = true)
                .apply { setPadding(0, dp(16), 0, 0) })
            form("Settings of " + if (frames.size == 1) frames[0].name else names(frames), v.view, "Save") {
                try {
                    val change = Fields.toJson(v.changed())
                    if (change.length() > 0) {
                        val text = change.toString()
                        each(frames) { it.command("set_config", JSONObject().put("set", JSONObject(text))) }
                    }
                    true
                } catch (e: FrameException) { message(e.message!!); false }
            }
        }
    }

    private fun log(f: Frame) {
        val key = Fleet.key ?: return
        work({
            f.open(key).use { c -> c.command("log").toString() + "\n\nPhotos that could not be read:\n" + (c.command("unreadable") as? JSONArray)?.strings().orEmpty().joinToString("\n") }
        }) { text ->
            val t = label(text, 11f).apply { typeface = android.graphics.Typeface.MONOSPACE; setTextIsSelectable(true) }
            val scroll = android.widget.ScrollView(this).apply { addView(column(16).apply { addView(t) }) }
            AlertDialog.Builder(this).setTitle("Log of ${f.name}").setView(scroll).setPositiveButton("Close", null)
                .setNeutralButton("Share") { _, _ ->
                    startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain")
                        .putExtra(Intent.EXTRA_SUBJECT, "Log of ${f.name}").putExtra(Intent.EXTRA_TEXT, text), "Share log"))
                }.show()
        }
    }

    // ------------------------------------------------------------ dialogs

    private fun askPassword(first: Boolean) {
        val e = EditText(this).apply { setSingleLine(true); inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD; setText(store.password) }
        val c = column(20).apply {
            addView(label("Enter the same fleet password as in the Windows app (there: Password). It protects the settings, the stored passwords and updates of all your frames."))
            addView(e, LinearLayout.LayoutParams(MATCH, WRAP).apply { topMargin = dp(14) })
        }
        form("Fleet password", c, if (first) "Continue" else "Save") {
            if (e.text.length < 8) { message("The fleet password has at least 8 characters."); false }
            else { store.password = e.text.toString(); store.save(); Fleet.key = null; searching = false; useKey(); takeShared()
                if (!Crypto.strong(store.password)) message("Somebody on your network could work out this fleet password by trying many.\n\nThe Windows app can make a safe one and give it to all frames: choose Password there, then \"Make a new one\".")
                true }
        }
    }

    private fun askNetworks() {
        val e = EditText(this).apply { setSingleLine(true); inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS; hint = "10.10.40.0/24"; setText(store.networks) }
        val c = column(20).apply {
            addView(label("Networks this phone is not part of, for example the frames' VLAN. Separate several with commas."))
            addView(e, LinearLayout.LayoutParams(MATCH, WRAP).apply { topMargin = dp(14) })
        }
        form("Networks to search", c, "Search") {
            try { Search.expand(e.text.toString()); store.networks = e.text.toString().trim(); store.save(); search(); true }
            catch (x: FrameException) { message(x.message!!); false }
        }
    }

    private fun sortMenu() {
        val all = SortBy.values()
        val items = all.map { it.label + if (it != store.sortBy) "" else if (store.descending) "  \u25BC" else "  \u25B2" }
        AlertDialog.Builder(this).setTitle("Sort by").setItems(items.toTypedArray()) { _, i ->
            store.descending = all[i] == store.sortBy && !store.descending
            store.sortBy = all[i]
            store.save(); redraw()
        }.show()
    }

    // ------------------------------------------------------------ photos for the NAS

    private fun photos(n: Int) = if (n == 1) "1 photo" else "$n photos"

    private fun choosePhotos() = startActivityForResult(Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE)
        .setType("image/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true), CHOOSE_PHOTOS)

    private fun uris(i: Intent): List<Uri> = i.clipData?.let { c -> (0 until c.itemCount).mapNotNull { c.getItemAt(it).uri } }?.takeIf { it.isNotEmpty() } ?: listOfNotNull(i.data)

    private fun sharedPhotos(i: Intent?): List<Uri> = when (i?.action) {
        Intent.ACTION_SEND -> listOfNotNull(i.getParcelableExtra<Uri>(Intent.EXTRA_STREAM))
        Intent.ACTION_SEND_MULTIPLE -> i.getParcelableArrayListExtra<Uri>(Intent.EXTRA_STREAM)?.filterNotNull() ?: listOf()
        else -> listOf()
    }

    private fun takeShared() {
        val s = shared
        shared = listOf()
        if (s.isEmpty()) return
        if (store.nasLogin() == null) askNas { addPhotos(s) } else addPhotos(s)
    }

    private fun addPhotos(uris: List<Uri>) {
        if (uris.isEmpty()) return
        if (picking) { message("Please finish adding the other photos first."); return }
        picking = true
        val before = state.text
        val p = Picker(applicationContext)
        state.text = "Reading ${photos(uris.size)}..."
        Fleet.background.execute {
            val error = try { p.read(uris) { i -> Fleet.main.post { Fleet.screen?.state?.text = "Reading photo ${i + 1} of ${uris.size}..." } }; null } catch (e: FrameException) { e.message }
            Fleet.main.post {
                val a = Fleet.screen ?: this
                a.state.text = before
                if (a.isFinishing || error != null || p.photos.isEmpty()) {
                    picking = false; p.discard()
                    a.message(error ?: p.refused.joinToString("\n"))
                } else a.confirmPhotos(p)
            }
        }
    }

    private fun confirmPhotos(p: Picker) {
        val high = p.photos.count { it.portrait }; val wide = p.photos.size - high
        val s = android.widget.Spinner(this)
        val by = listOf(if (wide > 0) "$wide landscape" else "", if (high > 0) "$high portrait" else "").filter { it != "" }.joinToString(", ")
        s.adapter = WrappingAdapter(this, listOf(Choice("", "By shape: $by"), Choice("landscape", "All on the landscape frames"), Choice("portrait", "All on the portrait frames")))
        val c = column(20).apply {
            addView(label("Show on", faint = true))
            addView(s, LinearLayout.LayoutParams(MATCH, WRAP).apply { topMargin = dp(5) })
            if (p.refused.isNotEmpty()) addView(label("Left out:\n" + p.refused.joinToString("\n")).apply { setPadding(0, dp(12), 0, 0) })
            addView(label("The photos are copied to the NAS. The originals stay on the phone.", faint = true).apply { setPadding(0, dp(12), 0, 0) })
        }
        form("Add ${photos(p.photos.size)}", c, "Add") {
            val to = listOf("", "landscape", "portrait")[s.selectedItemPosition]
            try {
                val box = Sender.box(this)
                for (x in p.photos) box.add(x.file, x.name, if (to != "") to else if (x.portrait) "portrait" else "landscape")
            } catch (e: IOException) { message(e.message!!) }
            Sender.schedule(applicationContext)
            sendPhotos()
            true
        }.setOnDismissListener { picking = false; p.discard() }
    }

    private fun sendPhotos() {
        Sender.start(this) { o ->
            val a = Fleet.screen
            val done = listOf(if (o.sent > 0) "${photos(o.sent)} copied to the NAS. The frames will fetch ${if (o.sent == 1) "it" else "them"} shortly." else "",
                if (o.known > 0) "${photos(o.known)} already there." else "").filter { it != "" }.joinToString(" ")
            val left = Sender.box(this).count()
            a?.message(if (o.problem == null) done else listOf(done, o.problem + (if (o.problem.endsWith('.')) "" else "."),
                if (o.offline) "${photos(left)} waiting on this phone. The app tries again by itself about every 15 minutes while on Wi-Fi." else "${photos(left)} waiting on this phone. Please check \"NAS for photos...\" in the menu.")
                .filter { it != "" }.joinToString("\n\n"))
        }
        redraw()
    }

    private fun waitingPhotos() {
        if (Sender.running) return
        val n = Sender.box(this).count()
        AlertDialog.Builder(this).setTitle("${photos(n)} waiting").setItems(arrayOf("Send now", "NAS for photos...", "Do not send")) { _, i ->
            when (i) {
                0 -> if (store.nasLogin() == null) askNas { sendPhotos() } else sendPhotos()
                1 -> askNas { sendPhotos() }
                else -> ask("Remove ${photos(n)} from the waiting list? The originals on the phone are not touched.", "Remove") {
                    if (!Sender.running) { Sender.box(this).clear(); Sender.schedule(applicationContext) }
                    redraw()
                }
            }
        }.setNegativeButton("Cancel", null).show()
    }

    private fun askNas(then: () -> Unit = {}) {
        val c = column(20)
        c.addView(label("Photos go to these folders on the NAS. The user must be allowed to write there; the frames' own user should stay read-only."))
        fun input(key: String, caption: String, start: String, kind: Int) = EditText(this).apply {
            setSingleLine(true); inputType = InputType.TYPE_CLASS_TEXT or kind; setText(store.nas[key] ?: start)
            c.addView(label(caption, faint = true).apply { setPadding(0, dp(12), 0, dp(5)) }); c.addView(this, LinearLayout.LayoutParams(MATCH, WRAP))
        }
        val l = input("landscape", "Folder for landscape photos", Fields.defaultPath("landscape"), InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS)
        val p = input("portrait", "Folder for portrait photos", Fields.defaultPath("portrait"), InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS)
        val u = input("user", "User name", "", InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS)
        val w = input("password", "Password", "", InputType.TYPE_TEXT_VARIATION_PASSWORD)
        val result = label("").apply { setPadding(0, dp(12), 0, 0) }
        c.addView(result)
        var d: AlertDialog? = null
        var checking = false
        d = form("NAS for photos", c, "Save") {
            if (!checking) {
                checking = true
                result.text = "Checking..."
                val login = NasLogin(l.text.toString().trim(), p.text.toString().trim(), u.text.toString().trim(), w.text.toString())
                Fleet.background.execute {
                    val e = try { login.check(); null } catch (e: FrameException) { e } catch (e: IOException) { e } catch (e: RuntimeException) { FrameException("The NAS answered in a way this app does not understand.") }
                    Fleet.main.post {
                        checking = false
                        if (e is FrameException) result.text = e.message
                        else {
                            // A NAS that is switched off cannot be asked; the photos then wait on the phone.
                            store.nas = hashMapOf("landscape" to login.landscape, "portrait" to login.portrait, "user" to login.user, "password" to login.password)
                            store.save()
                            d?.dismiss()
                            if (e != null) message("Saved, but not checked: ${e.message}. If the NAS is on, the network may keep this phone away from it (TCP port 445).")
                            then()
                        }
                    }
                }
            }
            false
        }
    }

    // ------------------------------------------------------------ files: updates and SD cards

    private fun chooseUpdate(frames: List<Frame>) {
        if (Fleet.rolling) { message("An update is already running."); return }
        updateFor = frames.map { it.id }
        startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), OPEN_UPDATE)
    }

    private fun prepareCard() {
        val v = FieldsView(this, Fields.cardDefaults + store.card)
        val c = column().apply {
            addView(label("The card must already hold the photo frame image; write that on a PC with Raspberry Pi Imager. Then connect the card to this phone with a USB card reader.", faint = true)
                .apply { setPadding(dp(20), dp(12), dp(20), 0) })
            addView(v.view)
            addView(label("Next, choose the drive FRAMESETUP in the menu at the top left and tap Save. Do not change the file name.", faint = true).apply { setPadding(dp(20), 0, dp(20), dp(12)) })
        }
        form("Prepare SD card", c, "Next") {
            val key = Fleet.key
            try {
                if (key == null) throw FrameException("Please set the fleet password first.")
                val all = v.values()
                cardText = Fields.cardFile(all, key)
                store.card = HashMap(all); store.save()
                startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("application/json").putExtra(Intent.EXTRA_TITLE, CARD_FILE), SAVE_CARD)
                true
            } catch (e: FrameException) { message(e.message!!); false }
        }
    }

    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (result != RESULT_OK || data == null) return
        if (request == CHOOSE_PHOTOS) { addPhotos(uris(data)); return }
        val uri = data.data ?: return
        when (request) {
            OPEN_UPDATE -> {
                val ids = updateFor
                work({
                    val file = contentResolver.openInputStream(uri)?.use { s ->
                        // Update files are around 30 MB; do not try to swallow a film by mistake.
                        val out = java.io.ByteArrayOutputStream(32 shl 20)
                        val b = ByteArray(1 shl 16)
                        while (true) { val n = s.read(b); if (n < 0) break; out.write(b, 0, n); if (out.size() > (200 shl 20)) throw FrameException("This is not a photo frame update file (.pfu).") }
                        out.toByteArray()
                    } ?: throw FrameException("The file could not be opened.")
                    file to UpdateFile.version(file)
                }) { (file, version) ->
                    val frames = shown.filter { it.id in ids }
                    if (frames.isEmpty()) message("The selected frames are no longer in the list. Please search again.")
                    else ask("Install version $version on ${names(frames)}?\n\nThe frames are updated one after the other, a few minutes each. Keep this app open until it is done. " +
                        "If one fails, it returns to its old version and the rest are left alone.", "Install") { install(frames, file, version) }
                }
            }
            SAVE_CARD -> {
                val text = cardText ?: return
                cardText = null
                work({ writeCard(uri, text) }) { problem ->
                    if (problem != null) message(problem)
                    else {
                        val name = store.card["name"] ?: ""
                        store.card["name"] = Fields.next(name); store.save()
                        message("The card for \"$name\" is ready. Eject it in the phone's notifications or storage settings, put it into the frame and switch the frame on. The form is now set for the next card.")
                    }
                }
            }
        }
    }

    /** Returns what went wrong, or null. */
    private fun writeCard(uri: Uri, text: String): String? {
        val out = try { contentResolver.openFileDescriptor(uri, "wt") } catch (e: SecurityException) { null } ?: return "The file could not be written."
        out.use { fd ->
            java.io.FileOutputStream(fd.fileDescriptor).let { it.write(text.toByteArray()); it.flush(); fd.fileDescriptor.sync() }
        }
        val name = contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
        if (name != null && name != CARD_FILE)
            return "Android saved the file as \"$name\", so the frame will not find it. Delete the older $CARD_FILE on the card in your files app and try again."
        // External storage documents are called "volume:path"; the file belongs at the top of the card.
        val id = uri.lastPathSegment ?: ""
        if (id.startsWith("primary:") || (':' in id && id.substringAfter(':') != CARD_FILE))
            return "The file was saved in the wrong place. Choose the drive FRAMESETUP itself, not a folder and not the phone's own storage, and try again."
        return null
    }

    // ------------------------------------------------------------ new versions

    /** By itself this stays quiet about everything that goes wrong: being offline is not worth a message. */
    private fun checkReleases(byHand: Boolean) {
        if (asking) return
        asking = true
        Fleet.asked = System.currentTimeMillis()
        if (byHand) state.text = "Looking for new versions..."
        Release.agent = "PhotoFrames/" + SelfUpdate.version(this)
        Fleet.background.execute {
            val r = try { Result.success(Release.latest()) } catch (e: FrameException) { Result.failure(e) }
            Fleet.main.post {
                asking = false
                r.getOrNull()?.let { Fleet.latest = it }
                val a = Fleet.screen ?: return@post
                a.redraw()
                if (!byHand) return@post
                a.state.text = "${Fleet.frames.size} frames"
                val now = Fleet.latest
                if (r.isFailure) a.message(r.exceptionOrNull()!!.message!!)
                else if (now == null) a.message("Nothing has been published yet.")
                else if (a.offerApp.visibility != View.VISIBLE && a.offerFrames.visibility != View.VISIBLE) a.message("Everything is up to date. The latest version is ${now.version}.")
            }
        }
    }

    private fun updateApp() {
        val r = Fleet.latest ?: return
        val file = r.app ?: return
        if (updating || Fleet.rolling) return
        ask("Update this app to version ${r.version}?\n\nAndroid may ask you to allow it. The app closes while it is replaced; open it again afterwards.", "Update") {
            updating = true; redraw()
            val app = applicationContext
            Fleet.background.execute {
                val bad = try { SelfUpdate.install(app, Release.get(file) { }); null } catch (e: FrameException) { e.message } catch (e: IOException) { "The new version could not be handed to Android: ${e.message}" } catch (e: SecurityException) { "Android refused the installation: ${e.message}" }
                if (bad != null) Fleet.main.post { updating = false; Fleet.screen?.let { it.updating = false; it.redraw(); it.message(bad) } }
            }
        }
    }

    private fun updateAll() {
        val r = Fleet.latest ?: return
        val file = r.frames ?: return
        if (Fleet.rolling) return
        val left = ArrayList<String>()
        // In the order of the list, so it is clear which one goes first; but one that is short of power is the worst to begin with.
        val frames = Release.behind(shown, r.version, left).sortedBy { it.lowPower }
        if (frames.isEmpty()) { redraw(); return }
        val low = frames.filter { it.lowPower }.joinToString(", ") { it.name }
        val metered = (getSystemService(Context.CONNECTIVITY_SERVICE) as android.net.ConnectivityManager).isActiveNetworkMetered
        ask("Update ${names(frames)} to version ${r.version}?\n\n\"${frames[0].name}\" goes first. " + (if (frames.size > 1) "The others follow one at a time, but only if that worked. " else "") +
            "It takes a few minutes per frame. Keep this app open and the frames switched on." +
            (if (metered) "\n\nThis downloads ${file.size shr 20} MB over a connection that may cost money." else "") +
            (if (low != "") "\n\nShort of power, which can make the update fail: $low." else "") +
            (if (left.isNotEmpty()) "\n\nLeft out:\n" + left.joinToString("\n") else ""), "Update") {
            val before = state.text
            work({
                val b = try {
                    Release.get(file) { p -> Fleet.main.post { Fleet.screen?.state?.text = "Downloading version ${r.version}: $p%" } }
                } finally { Fleet.main.post { Fleet.screen?.state?.text = before } }
                if (UpdateFile.version(b) != r.version) throw FrameException("The update file does not hold version ${r.version}.")
                b
            }) { b -> install(frames, b, r.version, left) }
        }
    }

    private fun install(frames: List<Frame>, file: ByteArray, version: String, left: List<String> = listOf()) {
        val key = Fleet.key ?: return
        if (Fleet.rolling) return
        Fleet.rolling = true
        frames.forEach { it.busy = "Waiting for its turn" }
        redraw()
        val wake = (getSystemService(Context.POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "photoframe:update")
        wake.acquire(frames.size * 15 * 60_000L)
        val app = applicationContext
        Fleet.background.execute {
            var end = "Version $version is installed on ${names(frames)}." + if (left.isEmpty()) "" else "\n\nLeft out:\n" + left.joinToString("\n")
            try {
                for ((i, f) in frames.withIndex()) {
                    try {
                        f.install(key, file) { s -> f.busy = s; Fleet.main.post { Fleet.screen?.redraw() } }
                        f.busy = null
                    } catch (e: Exception) {
                        end = "${f.name}: ${e.message}" + if (i + 1 < frames.size) "\n\nThe remaining frames were not changed." else ""
                        break
                    }
                }
            } finally {
                if (wake.isHeld) wake.release()
                Fleet.main.post {
                    frames.forEach { it.busy = null }
                    Fleet.rolling = false
                    val a = Fleet.screen
                    if (a != null) { a.redraw(); a.message(end) } else android.widget.Toast.makeText(app, end, android.widget.Toast.LENGTH_LONG).show()
                }
            }
        }
    }

    private companion object {
        const val OPEN_UPDATE = 1
        const val SAVE_CARD = 2
        const val CHOOSE_PHOTOS = 3
        const val CARD_FILE = "frame-setup.json"
    }
}
