package photoframe.manager

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.media.ExifInterface
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.OpenableColumns
import java.io.File

/** Sends the waiting photos, for the screen as well as for the background job. Used from the main thread only. */
object Sender {
    private var box: Outbox? = null
    var running = false; private set
    /** For the line above the list. */
    var progress = ""; private set
    var problem: String? = null; private set
    @Volatile private var stop = false

    fun box(c: Context) = box ?: Outbox(File(c.filesDir, "outbox")).also { box = it }

    fun start(context: Context, done: (Outbox.Outcome) -> Unit = {}): Boolean {
        val app = context.applicationContext
        if (running || box(app).count() == 0) return false
        val login = Store(app).nasLogin() ?: return false
        running = true; stop = false; progress = "Connecting to the NAS..."
        val wake = (app.getSystemService(Context.POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "photoframe:photos")
        wake.acquire(30 * 60_000L)
        Fleet.background.execute {
            val o = box(app).send(login, { stop }) { n, all -> Fleet.main.post { progress = "Sending photo ${n + 1} of $all to the NAS"; Fleet.screen?.redraw() } }
            Fleet.main.post {
                if (wake.isHeld) wake.release()
                running = false; problem = o.problem
                schedule(app)
                if (o.sent > 0) tellFrames()
                // Photos may have been added while the last one was being finished.
                if (o.problem != null || !start(app) { p -> done(Outbox.Outcome(o.sent + p.sent, o.known + p.known, p.problem, p.offline)) }) done(o)
                Fleet.screen?.redraw()
            }
        }
        return true
    }

    fun interrupt() { stop = true }

    /** Frames look by themselves every few minutes; this only makes it quicker. */
    private fun tellFrames() {
        val key = Fleet.key ?: return
        for (f in Fleet.frames.values.filter { it.keyOk && it.busy == null })
            Fleet.background.execute { try { f.open(key).use { it.command("sync") } } catch (e: FrameException) { } }
    }

    /** As long as photos are waiting, Android wakes the app about every 15 minutes while on Wi-Fi. */
    fun schedule(c: Context) {
        val jobs = c.getSystemService(Context.JOB_SCHEDULER_SERVICE) as JobScheduler
        val waiting = box(c).count() > 0
        val planned = jobs.allPendingJobs.any { it.id == 1 }
        if (!waiting) { if (planned) jobs.cancel(1) }
        else if (!planned) jobs.schedule(JobInfo.Builder(1, ComponentName(c, UploadJob::class.java))
            .setRequiredNetworkType(JobInfo.NETWORK_TYPE_UNMETERED).setPeriodic(15 * 60_000L).setPersisted(true).build())
    }
}

class UploadJob : JobService() {
    override fun onStartJob(p: JobParameters): Boolean = Sender.start(this) { jobFinished(p, false) }
    override fun onStopJob(p: JobParameters): Boolean { Sender.interrupt(); return false }
}

/** A photo the user picked, already copied into the app's own storage. */
class Picked(val file: File, val name: String, val portrait: Boolean)

/** Copies picked photos and looks at them. Touches no screen, so it may run in the background. */
class Picker(private val c: Context) {
    val photos = ArrayList<Picked>()
    val refused = ArrayList<String>()
    private val dir = File(c.filesDir, "picked").apply { deleteRecursively(); mkdirs() }

    fun read(uris: List<Uri>, say: (Int) -> Unit) {
        for ((i, u) in uris.withIndex()) {
            say(i)
            var name = "photo"
            try {
                if (dir.usableSpace < 300L shl 20) throw FrameException("There is not enough free space on this phone. Please add fewer photos at a time.")
                name = c.contentResolver.query(u, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { if (it.moveToFirst()) it.getString(0) else null }
                    ?: u.lastPathSegment ?: name
                val f = File(dir, "$i")
                (c.contentResolver.openInputStream(u) ?: throw java.io.IOException()).use { s -> f.outputStream().use { s.copyTo(it) } }
                val type = f.inputStream().use { s -> val b = ByteArray(16); var n = 0; while (n < 16) { val k = s.read(b, n, 16 - n); if (k < 0) break; n += k }; PhotoType.of(b.copyOf(n)) }
                // Raw camera files look like TIFF but are not something a frame can show.
                val raw = type == "tif" && name.substringAfterLast('.', "tif").lowercase() !in listOf("tif", "tiff")
                val wide = if (type == null || raw) null else shape(f)
                if (type == null || raw) refused += "$name: not a photo the frames can show"
                else if (wide == null && type != "tif") refused += "$name: damaged"
                else { photos += Picked(f, PhotoType.fileName(name, type), wide == false); continue }
                f.delete()
            } catch (e: FrameException) { discard(); throw e
            } catch (e: Exception) { refused += "$name: could not be opened" }
        }
    }

    fun discard() { dir.deleteRecursively() }

    /** True if wider than high (or square) the way it is meant to be looked at; null if it cannot be read. */
    private fun shape(f: File): Boolean? = if (Build.VERSION.SDK_INT >= 28) Shape28.of(f) else {
        val o = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(f.path, o)
        val turned = try { ExifInterface(f.path).getAttributeInt(ExifInterface.TAG_ORIENTATION, 0) in 5..8 } catch (e: java.io.IOException) { false }
        if (o.outWidth <= 0) null else if (turned) o.outHeight >= o.outWidth else o.outWidth >= o.outHeight
    }
}

/** In a class of its own because Android 8 does not have ImageDecoder. */
private object Shape28 {
    private class Known : RuntimeException()

    fun of(f: File): Boolean? {
        var wide: Boolean? = null
        try {
            // The size is all that is wanted: leave before the whole picture is decoded.
            ImageDecoder.decodeBitmap(ImageDecoder.createSource(f)) { _, info, _ -> wide = info.size.let { it.width >= it.height }; throw Known() }
        } catch (e: Known) { } catch (e: java.io.IOException) { }
        return wide
    }
}
