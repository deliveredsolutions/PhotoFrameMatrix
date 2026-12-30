package photoframe.manager

import android.content.Context
import android.content.res.ColorStateList
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.text.TextUtils
import android.view.Gravity
import android.view.View
import android.widget.LinearLayout
import android.widget.TextView
import org.json.JSONObject

/** The colours of res/values/look.xml and of the Windows app, for what is drawn from code. */
object Look {
    const val SIDE = 0xFF1B2238.toInt()
    const val CARD = 0xFF202842.toInt()
    const val RAISED = 0xFF2B3556.toInt()
    const val LINE = 0xFF384368.toInt()
    const val TEXT = 0xFFF2F5FF.toInt()
    const val FAINT = 0xFF9AA6CB.toInt()
    const val ACCENT = 0xFF3D63F5.toInt()
    const val LIGHT = 0xFF91A8FF.toInt()
    const val GOOD = 0xFF3DCF8E.toInt()
    const val WARN = 0xFFF7C548.toInt()
    const val BAD = 0xFFF25C62.toInt()
    /** On the blue card. */
    const val PALE = 0xFFD9E1FF.toInt()
    const val BAR = 0xFF849EFF.toInt()

    fun light(h: Health) = when (h) { Health.UNREACHABLE -> BAD; Health.UNHEALTHY -> WARN; Health.HEALTHY -> GOOD; Health.UNKNOWN -> LINE }
    fun words(h: Health) = when (h) { Health.UNREACHABLE -> "Not reachable"; Health.UNHEALTHY -> "Needs attention"; Health.HEALTHY -> "Healthy"; Health.UNKNOWN -> "Checking" }
}

fun Context.round(color: Int, radius: Int = 14, edge: Int = 0) = GradientDrawable().apply {
    setColor(color)
    setCornerRadius(dp(radius).toFloat())
    if (edge != 0) setStroke(dp(2), edge)
}

/** The same, for something that can be tapped. */
fun Context.tappable(color: Int, radius: Int = 14, edge: Int = 0): Drawable = RippleDrawable(ColorStateList.valueOf(0x33FFFFFF), round(color, radius, edge), null)

fun Context.picture(name: String): Drawable? = getDrawable(resources.getIdentifier(name, "drawable", packageName))

/** A small picture frame after the name, lying or standing. */
fun TextView.shape(orientation: String) {
    contentDescription = if (orientation == "") null else "$text, $orientation"
    if (tag == orientation) return
    tag = orientation
    val d = if (orientation == "landscape" || orientation == "portrait") context.picture(orientation)?.mutate()?.apply { setTint(Look.FAINT) } else null
    setCompoundDrawablesWithIntrinsicBounds(null, null, d, null)
    setCompoundDrawablePadding(context.dp(8))
}

private fun Context.line(vararg v: View) = LinearLayout(this).apply { setBaselineAligned(false); v.forEach { addView(it, LinearLayout.LayoutParams(0, WRAP, 1f)) } }

/** Three figures and the temperatures of all frames, above the list. */
class Overview(private val c: Context, private val open: (Frame) -> Unit) {
    private inner class Figure(caption: String) {
        val big = c.label("", 24f, bold = true)
        val note = c.label("", 12f, faint = true).apply { setMaxLines(3); ellipsize = TextUtils.TruncateAt.END }
        val card = c.column(12).apply { background = c.round(Look.CARD); addView(c.label(caption, 12f, faint = true)); addView(big); addView(note) }
        fun show(b: String, n: String, colour: Int = Look.TEXT) { big.text = b; note.text = n; big.setTextColor(colour) }
    }

    private val online = Figure("Online")
    private val attention = Figure("Attention")
    private val photos = Figure("Photos")
    private val nasLight = View(c)
    private val nasWord = c.label("", 15f, bold = true)
    private val nasNote = c.label("", 12f, faint = true).apply { gravity = Gravity.RIGHT }
    private val nas = LinearLayout(c).apply {
        setGravity(Gravity.CENTER_VERTICAL)
        background = c.round(Look.CARD)
        setPadding(c.dp(12), c.dp(10), c.dp(12), c.dp(10))
        addView(c.label("NAS", 12f, faint = true), LinearLayout.LayoutParams(WRAP, WRAP).apply { rightMargin = c.dp(12) })
        addView(nasLight, LinearLayout.LayoutParams(c.dp(10), c.dp(10)).apply { rightMargin = c.dp(8) })
        addView(nasWord, LinearLayout.LayoutParams(WRAP, WRAP).apply { rightMargin = c.dp(12) })
        addView(nasNote, LinearLayout.LayoutParams(0, WRAP, 1f))
    }
    private val bars = LinearLayout(c).apply { setBaselineAligned(false); setGravity(Gravity.BOTTOM); setPadding(0, c.dp(8), 0, 0) }
    private val heat = c.column(12).apply { background = c.round(Look.ACCENT); addView(c.label("Temperature of the frames", 13f, bold = true)); addView(bars, LinearLayout.LayoutParams(MATCH, WRAP)) }
    private val content = c.column().apply {
        val figures = LinearLayout(c).apply {
            setBaselineAligned(false)
            // As high as the highest of the three.
            listOf(online, attention, photos).forEachIndexed { i, f -> addView(f.card, LinearLayout.LayoutParams(0, MATCH, 1f).apply { if (i > 0) leftMargin = c.dp(10) }) }
        }
        addView(figures, LinearLayout.LayoutParams(MATCH, WRAP).apply { bottomMargin = c.dp(10) })
        addView(nas, LinearLayout.LayoutParams(MATCH, WRAP).apply { bottomMargin = c.dp(10) })
        addView(heat, LinearLayout.LayoutParams(MATCH, WRAP).apply { bottomMargin = c.dp(10) })
    }
    val view = c.column().apply { setPadding(c.dp(12), 0, c.dp(12), 0); addView(content, LinearLayout.LayoutParams(MATCH, WRAP)) }
    private var drawn: Any? = null

    fun show(all: List<Frame>) {
        content.visibility = if (all.isEmpty()) View.GONE else View.VISIBLE
        val on = all.filter { it.keyOk && it.note == "" && it.status != null }
        val off = all - on
        online.show("${on.size}/${all.size}", if (off.isEmpty()) "All frames answer" else "Not: " + off.joinToString(", ") { it.name })
        val bad = all.filter { it.health == Health.UNHEALTHY }
        attention.show("${bad.size}", if (bad.isEmpty()) "Everything is fine" else bad.joinToString(", ") { it.name }, if (bad.isEmpty()) Look.TEXT else Look.WARN)
        // Frames of one orientation all hold the same photos, so adding them up would count each photo many times.
        val kinds = listOf("landscape", "portrait").mapNotNull { o -> on.filter { it.orientation == o }.map { it.status!!.optInt("photos") }.maxOrNull()?.let { o to it } }
        photos.show(if (kinds.isEmpty()) "-" else "${kinds.sumOf { it.second }}", kinds.joinToString("\n") { "${it.second} ${it.first}" })

        Frame.nas(on).let { nasWord.text = it.word; nasNote.text = it.note; nasLight.background = circle(if (it.word == "Offline") Look.FAINT else Look.light(it.light)) }

        val warm = on.mapNotNull { f -> f.status!!.number("temperature")?.let { Triple(f, f.name, Math.round(it)) } }
        heat.visibility = if (warm.isEmpty()) View.GONE else View.VISIBLE
        if (warm == drawn) return
        drawn = warm
        bars.removeAllViews()
        for ((f, name, t) in warm) {
            fun text(s: String, size: Float, colour: Int) = c.label(s, size).apply { setTextColor(colour); setSingleLine(true); ellipsize = TextUtils.TruncateAt.END; gravity = Gravity.CENTER }
            // From 20 degrees, about room temperature, to 90, where the Pi slows down.
            val h = c.dp(4) + (c.dp(56) * ((t - 20) / 70f).coerceIn(0f, 1f)).toInt()
            bars.addView(c.column().apply {
                setGravity(Gravity.CENTER_HORIZONTAL)
                addView(text("$t°", 11f, Look.TEXT), LinearLayout.LayoutParams(MATCH, WRAP))
                addView(View(c).apply { background = c.round(if (t >= 80) Look.WARN else Look.BAR, 5) }, LinearLayout.LayoutParams(c.dp(18), h).apply { topMargin = c.dp(3); bottomMargin = c.dp(4) })
                addView(text(name, 10f, Look.PALE), LinearLayout.LayoutParams(MATCH, WRAP))
                contentDescription = "$name $t degrees"
                setOnClickListener { open(f) }
            }, LinearLayout.LayoutParams(0, WRAP, 1f))
        }
    }
}

/** Everything about one frame, as the head of the dialog with its actions. */
fun Context.details(f: Frame): View = column().apply {
    setPadding(dp(24), dp(20), dp(24), dp(4))
    val h = f.health
    addView(LinearLayout(context).apply {
        setGravity(Gravity.CENTER_VERTICAL)
        addView(View(context).apply { background = circle(Look.light(h)); contentDescription = Look.words(h) }, LinearLayout.LayoutParams(dp(12), dp(12)).apply { rightMargin = dp(10) })
        addView(label(f.name, 20f, bold = true).apply { shape(f.orientation) }, LinearLayout.LayoutParams(WRAP, WRAP))
    })
    val status = f.statusText()
    if (status != "") addView(label(status, 14f).apply { setPadding(0, dp(4), 0, 0); setTextColor(if (h == Health.HEALTHY || h == Health.UNKNOWN) Look.FAINT else Look.light(h)) })
    // On its side a phone has no room for more than the actions.
    if (resources.displayMetrics.let { it.heightPixels / it.density } < 560) return@apply
    val s = f.status
    val facts = ArrayList<Pair<String, String>>()
    fun fact(k: String, v: String?) { if (!v.isNullOrBlank()) facts += k to v }
    if (s != null && f.note == "") {
        fact("Temperature", s.number("temperature")?.let { "${Math.round(it)} °C" })
        fact("Power", s.number("power_dips")?.toInt()?.let { if (it == 0) "Fine" else if (it == 1) "Dropped once" else "Dropped $it times" })
        fact("Wi-Fi", s.text("ssid") + (s.number("signal")?.toInt()?.takeIf { it < 0 }?.let { " ($it dBm)" } ?: ""))
        fact("Switched on for", s.number("uptime_secs")?.let { ago(it.toLong()) })
        fact("Free on the SD card", s.number("free_mb")?.let { if (it >= 1024) "%.1f GB".format(java.util.Locale.ROOT, it / 1024) else "${it.toInt()} MB" })
    }
    fact("Address", f.ip)
    fact("Version", f.version + (s?.text("slot") ?: "").let { if (it == "") "" else ", system $it" })
    fact("Last update", s?.text("last_update"))
    for (two in facts.chunked(2)) {
        val cells = two.map { (k, v) -> column().apply { addView(label(k, 12f, faint = true)); addView(label(v, 14f)) } as View } + if (two.size == 1) listOf(View(context)) else listOf()
        addView(line(*cells.toTypedArray()).apply { setPadding(0, dp(10), 0, 0) })
    }
    addView(View(context).apply { setBackgroundColor(Look.LINE) }, LinearLayout.LayoutParams(MATCH, dp(1)).apply { topMargin = dp(14) })
}

private fun ago(s: Long) = when {
    s < 120 -> "$s seconds"
    s < 2 * 3600 -> "${s / 60} minutes"
    s < 2 * 86400 -> "${s / 3600} hours"
    else -> "${s / 86400} days"
}

private fun JSONObject.number(k: String): Double? = optDouble(k, Double.NaN).takeIf { !it.isNaN() }

/** The buttons along the bottom edge. The first one is where you are. */
fun Context.navigation(vararg b: Triple<String, String, () -> Unit>) = LinearLayout(this).apply {
    setBackgroundColor(Look.SIDE)
    setPadding(dp(8), dp(6), dp(8), dp(6))
    b.forEachIndexed { i, (text, icon, then) ->
        addView(TextView(context).apply {
            this.text = text
            textSize = 12f
            gravity = Gravity.CENTER
            setSingleLine(true)
            setTextColor(if (i == 0) Look.TEXT else Look.FAINT)
            setCompoundDrawablesWithIntrinsicBounds(null, picture(icon)?.mutate()?.apply { setTint(if (i == 0) Look.TEXT else Look.FAINT) }, null, null)
            setCompoundDrawablePadding(dp(2))
            setPadding(0, dp(7), 0, dp(7))
            background = tappable(if (i == 0) Look.ACCENT else Look.SIDE, 12)
            setOnClickListener { then() }
        }, LinearLayout.LayoutParams(0, WRAP, 1f).apply { if (i > 0) leftMargin = dp(6) })
    }
}
