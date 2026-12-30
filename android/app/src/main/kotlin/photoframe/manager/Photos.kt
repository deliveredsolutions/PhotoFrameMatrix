package photoframe.manager

import org.json.JSONObject
import java.io.File
import java.io.IOException

/** File types the frames can show. */
object PhotoType {
    private val types = listOf(listOf("jpg", "jpeg"), listOf("png"), listOf("gif"), listOf("webp"), listOf("bmp"), listOf("tif", "tiff"), listOf("heic", "heif"))

    /** The usual ending of a photo with these first bytes, or null if the frames cannot show it. */
    fun of(b: ByteArray): String? {
        fun text(at: Int, s: String) = b.size >= at + s.length && s.indices.all { b[at + it] == s[it].code.toByte() }
        return when {
            b.size > 2 && b[0] == 0xFF.toByte() && b[1] == 0xD8.toByte() && b[2] == 0xFF.toByte() -> "jpg"
            text(1, "PNG") -> "png"
            text(0, "GIF8") -> "gif"
            text(0, "RIFF") && text(8, "WEBP") -> "webp"
            text(0, "BM") -> "bmp"
            text(0, "II*\u0000") || text(0, "MM\u0000*") -> "tif"
            text(4, "ftyp") && listOf("heic", "heix", "heim", "heis", "mif1").any { text(8, it) } -> "heic"
            else -> null
        }
    }

    /** A name that a NAS accepts, that the frames do not skip, and whose ending fits the content. */
    fun fileName(name: String, type: String): String {
        val clean = name.map { if (it < ' ' || it in "\\/:*?\"<>|") '_' else it }.joinToString("").trim().trimStart('.', '@', ' ')
        val ending = clean.substringAfterLast('.', "")
        val fits = types.first { type in it }.any { it.equals(ending, ignoreCase = true) }
        var base = (if (fits) clean.substringBeforeLast('.') else clean).trimEnd('.', ' ')
        if (base.length > 120) base = base.substring(0, 120).trimEnd('.', ' ')
        if (base.isNotEmpty() && Character.isHighSurrogate(base.last())) base = base.dropLast(1)
        return base.ifEmpty { "photo" } + "." + if (fits) ending else type
    }
}

/** Where photos go, and as whom. */
class NasLogin(val landscape: String, val portrait: String, val user: String, val password: String) {
    fun folder(kind: String) = NasPath(if (kind == "portrait") portrait else landscape)

    /** Returns quietly if photos can be added to both folders. */
    fun check() {
        if (user.isBlank() || password == "") throw FrameException("Please enter the user name and password.")
        for (p in listOf(folder("landscape"), folder("portrait"))) Smb(p.host, user.trim(), password).use { it.open(p.share); it.checkFolder(p) }
    }
}

/**
 * Photos on their way to the NAS. They are copied here first, so nothing is lost if the NAS is off, the app is closed
 * or the battery runs out; a photo leaves this folder only once it is safely on the NAS.
 */
class Outbox(private val dir: File) {
    class Item(val photo: File, val note: File, val name: String, val kind: String)
    class Outcome(val sent: Int, val known: Int, val problem: String?, val offline: Boolean)

    init { dir.mkdirs() }

    fun items(): List<Item> = (dir.listFiles() ?: arrayOf()).filter { it.name.endsWith(".json") }.sortedBy { it.name }.mapNotNull { n ->
        val p = File(dir, n.name.removeSuffix(".json") + ".photo")
        try { val j = JSONObject(n.readText()); if (p.exists()) Item(p, n, j.getString("name"), j.getString("kind")) else null } catch (e: org.json.JSONException) { null }
    }

    fun count() = dir.list()?.count { it.endsWith(".json") } ?: 0

    /** Takes over `file`, which must be on the same storage. */
    fun add(file: File, name: String, kind: String) = synchronized(this) {
        val id = "%013d-%s".format(System.currentTimeMillis(), Crypto.hex(Crypto.random(6)))
        if (!file.renameTo(File(dir, "$id.photo"))) throw IOException("The photo could not be stored on this phone.")
        // The note comes last and in one piece: without it the photo does not count yet.
        val t = File(dir, "$id.tmp")
        t.writeText(JSONObject().put("name", name).put("kind", kind).toString())
        if (!t.renameTo(File(dir, "$id.json"))) throw IOException("The photo could not be stored on this phone.")
    }

    fun clear() = items().forEach { it.note.delete(); it.photo.delete() }

    /** Sends everything there is. `say` hears how many are done and how many there are. Only one of these runs at a time. */
    fun send(login: NasLogin, stop: () -> Boolean = { false }, say: (Int, Int) -> Unit = { _, _ -> }): Outcome = synchronized(sending) {
        var sent = 0; var known = 0
        val open = HashMap<String, Smb>()
        try {
            while (true) {
                val left = items()
                val i = left.firstOrNull() ?: break
                if (stop()) return Outcome(sent, known, "Interrupted", true)
                say(sent + known, sent + known + left.size)
                val p = login.folder(i.kind)
                val nas = open.getOrPut("${p.host}\\${p.share}".lowercase()) { Smb(p.host, login.user.trim(), login.password).also { s -> try { s.open(p.share) } catch (e: Exception) { s.close(); throw e } } }
                if (nas.put(i.photo, p, i.name, "." + i.photo.name + ".part") == null) known++ else sent++
                i.note.delete(); i.photo.delete()
            }
            Outcome(sent, known, null, false)
        } catch (e: NasOffline) { Outcome(sent, known, e.message, true)
        } catch (e: FrameException) { Outcome(sent, known, e.message, false)
        } catch (e: IOException) { Outcome(sent, known, "A photo could not be read: ${e.message}", false)
        } catch (e: RuntimeException) { Outcome(sent, known, "The NAS answered in a way this app does not understand (${e.javaClass.simpleName}).", false)
        } finally { open.values.forEach { it.close() } }
    }

    private companion object { val sending = Any() }
}
