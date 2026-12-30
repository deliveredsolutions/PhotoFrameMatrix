package photoframe.manager

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build

/** Replaces this app with a newer version. Android checks that it is signed with the same key. */
object SelfUpdate {
    fun version(c: Context): String = c.packageManager.getPackageInfo(c.packageName, 0).versionName ?: ""

    fun install(c: Context, apk: ByteArray) {
        val installer = c.packageManager.packageInstaller
        // Leftovers of attempts that were not confirmed.
        for (s in installer.mySessions) try { installer.abandonSession(s.sessionId) } catch (e: SecurityException) { }
        val p = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        p.setAppPackageName(c.packageName)
        // From Android 12 on an app may update itself without another question. Android decides, and asks if in doubt.
        if (Build.VERSION.SDK_INT >= 31) try { p.javaClass.getMethod("setRequireUserAction", Int::class.javaPrimitiveType).invoke(p, 2) } catch (e: ReflectiveOperationException) { }
        val id = installer.createSession(p)
        installer.openSession(id).use { s ->
            s.openWrite("app", 0, apk.size.toLong()).use { it.write(apk); s.fsync(it) }
            // The answer is filled into this intent, so it must be changeable; Android 12 wants that said (FLAG_MUTABLE).
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or if (Build.VERSION.SDK_INT >= 31) 0x02000000 else 0
            s.commit(PendingIntent.getBroadcast(c, id, Intent(c, InstallAnswer::class.java), flags).intentSender)
        }
    }
}

/** What Android says about the installation. On success it does not get this far: the old app has ended. */
class InstallAnswer : BroadcastReceiver() {
    override fun onReceive(c: Context, i: Intent) {
        val a = Fleet.screen
        when (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> i.getParcelableExtra<Intent>(Intent.EXTRA_INTENT)?.let { a?.startActivity(it) }
            PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> { }
            PackageInstaller.STATUS_FAILURE_BLOCKED -> a?.message("Android blocked the installation. On Samsung phones, switch off Settings > Security and privacy > Auto Blocker and try again.")
            else -> a?.message("Android did not install the new version: ${i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: "no reason given"}. The present version stays in use.")
        }
        a?.updating = false
        a?.redraw()
    }
}
