package photoframe.manager

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.DialogInterface
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.text.InputType
import android.view.View
import android.view.ViewGroup
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner
import android.widget.TextView

const val MATCH = ViewGroup.LayoutParams.MATCH_PARENT
const val WRAP = ViewGroup.LayoutParams.WRAP_CONTENT

fun Context.dp(v: Int) = (v * resources.displayMetrics.density + 0.5f).toInt()

fun Context.column(pad: Int = 0) = LinearLayout(this).apply {
    orientation = LinearLayout.VERTICAL
    setPadding(dp(pad), dp(pad), dp(pad), dp(pad))
}

fun Context.label(text: String, size: Float = 14f, bold: Boolean = false, faint: Boolean = false) = TextView(this).apply {
    this.text = text
    textSize = size
    if (bold) setTypeface(Typeface.create("sans-serif-medium", Typeface.NORMAL))
    setTextColor(if (faint) Look.FAINT else Look.TEXT)
}

fun circle(color: Int) = GradientDrawable().apply {
    setShape(GradientDrawable.OVAL)
    setColor(color)
}

fun Activity.message(text: String) {
    if (!isFinishing) AlertDialog.Builder(this).setMessage(text).setPositiveButton("OK", null).show()
}

fun Activity.ask(text: String, yes: String, then: () -> Unit) {
    AlertDialog.Builder(this).setMessage(text).setNegativeButton("Cancel", null)
        .setPositiveButton(yes) { _, _ -> then() }.show()
}

/** A dialog whose main button only closes it when `accept` says the input is fine. */
fun Activity.form(title: String, content: View, button: String, accept: () -> Boolean): AlertDialog {
    val scroll = ScrollView(this).apply { addView(content) }
    val d = AlertDialog.Builder(this).setTitle(title).setView(scroll).setCancelable(false)
        .setNegativeButton("Cancel", null).setPositiveButton(button, null).create()
    d.show()
    d.getButton(DialogInterface.BUTTON_POSITIVE).setOnClickListener { if (accept()) d.dismiss() }
    return d
}

/** Android's own row layouts cut long entries off after one line; these wrap. */
class WrappingAdapter(private val c: Context, items: List<Choice>) : ArrayAdapter<Choice>(c, 0, items) {
    private fun row(i: Int, old: View?, pad: Int) = ((old as? TextView) ?: c.label("", 16f).apply {
        setPadding(c.dp(pad), c.dp(12), c.dp(pad), c.dp(12))
        minHeight = c.dp(48)
    }).apply { text = getItem(i).toString() }
    override fun getView(i: Int, old: View?, parent: ViewGroup?): View = row(i, old, 4)
    override fun getDropDownView(i: Int, old: View?, parent: ViewGroup?): View = row(i, old, 16)
}

/** The input fields for frame settings. `null` as a value means: the selected frames differ. */
class FieldsView(private val activity: Activity, initial: Map<String, String?>) {
    val view = activity.column(20)
    private val read = LinkedHashMap<String, () -> String?>()
    private val write = HashMap<String, (String) -> Unit>()
    private var onOrientation: (String?) -> Unit = {} // must stay above init, which replaces it

    init {
        for (f in Fields.all.filter { it.key in initial }) {
            f.head?.let { view.addView(activity.label(it, 16f, bold = true).apply { setPadding(0, activity.dp(if (read.isEmpty()) 0 else 24), 0, 0) }) }
            view.addView(activity.label(f.label, faint = true).apply { setPadding(0, activity.dp(12), 0, activity.dp(5)) })
            if (f.choices != null) addChoice(f, f.choices, initial[f.key]) else addText(f, initial[f.key])
        }
        followOrientation()
    }

    private fun addText(f: Fields.Field, value: String?) {
        val e = EditText(activity)
        e.setSingleLine(true)
        e.inputType = when {
            f.number -> InputType.TYPE_CLASS_NUMBER
            f.secret -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
            else -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        }
        if (value == null) e.hint = "(different values)" else e.setText(value)
        // Left empty on frames that differ means: leave each as it is.
        read[f.key] = { e.text.toString().let { if (value == null && it == "") null else it } }
        write[f.key] = { e.setText(it) }
        view.addView(e, LinearLayout.LayoutParams(MATCH, WRAP))
    }

    private fun addChoice(f: Fields.Field, choices: List<Choice>, value: String?) {
        // An unknown value (from a newer frame version) is kept as it is and shown by its raw name.
        val known = choices.firstOrNull { it.value == value }
        val items = if (value == null) listOf(Choice("", "(different values)")) + choices
            else if (known == null) listOf(Choice(value, value)) + choices else choices
        val s = Spinner(activity)
        s.adapter = WrappingAdapter(activity, items)
        s.setSelection(if (known == null) 0 else choices.indexOf(known))
        read[f.key] = { items[s.selectedItemPosition].value.let { if (value == null && it == "") null else it } }
        if (f.key == "orientation") s.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(p: AdapterView<*>?, v: View?, i: Int, id: Long) = onOrientation(read[f.key]!!())
            override fun onNothingSelected(p: AdapterView<*>?) {}
        }
        view.addView(s, LinearLayout.LayoutParams(MATCH, WRAP))
    }

    /** The suggested folder follows the orientation, unless it was changed by hand. */
    private fun followOrientation() {
        val path = read["nas.path"] ?: return
        onOrientation = { now ->
            if (now != null && path() != Fields.defaultPath(now) && listOf("landscape", "portrait").any { path() == Fields.defaultPath(it) })
                write["nas.path"]!!(Fields.defaultPath(now))
        }
    }

    fun set(key: String, value: String) = write[key]!!(value)

    fun values(): Map<String, String> = read.mapNotNull { (k, r) -> r()?.let { k to it } }.toMap()

    private val start = values()
    fun changed(): Map<String, String> = values().filter { (k, v) -> start[k] != v }
}
