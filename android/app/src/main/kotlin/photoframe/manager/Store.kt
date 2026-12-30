package photoframe.manager

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONObject
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Encrypts with a key that lives in the phone's secure hardware and cannot be copied off it. */
class PhoneVault {
    private fun key(): SecretKey {
        val ks = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (ks.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        g.init(KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM).setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build())
        return g.generateKey()
    }

    fun seal(text: String): String {
        val c = Cipher.getInstance(MODE).apply { init(Cipher.ENCRYPT_MODE, key()) }
        val ct = c.doFinal(text.toByteArray())
        return Base64.encodeToString(c.iv + ct, Base64.NO_WRAP)
    }

    fun open(sealed: String): String {
        val b = Base64.decode(sealed, Base64.NO_WRAP)
        val c = Cipher.getInstance(MODE).apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, b, 0, 12)) }
        return String(c.doFinal(b, 12, b.size - 12))
    }

    private companion object { const val ALIAS = "settings"; const val MODE = "AES/GCM/NoPadding" }
}

/** Settings of this app. */
class Store(context: Context) {
    private val prefs = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val vault = PhoneVault()
    var password = ""
    var networks = ""
    /** Last values used for an SD card, so ten cards do not mean typing everything ten times. */
    var card = HashMap<String, String>()
    /** Where this phone sends photos: landscape, portrait, user, password. */
    var nas = HashMap<String, String>()
    var sortBy = SortBy.NAME
    var descending = false

    init {
        val s = prefs.getString("all", null)
        if (s != null) try {
            val j = JSONObject(vault.open(s))
            password = j.text("password"); networks = j.text("networks"); descending = j.optBoolean("descending")
            sortBy = SortBy.values().firstOrNull { it.name == j.text("sort") } ?: SortBy.NAME
            j.optJSONObject("card")?.let { c -> for (k in c.keys()) card[k] = c.text(k) }
            j.optJSONObject("nas")?.let { c -> for (k in c.keys()) nas[k] = c.text(k) }
        } catch (e: GeneralSecurityException) {
            // The phone lost the key (e.g. restored from a backup): start afresh.
        } catch (e: org.json.JSONException) {
        } catch (e: IllegalArgumentException) {
        }
    }

    fun save() {
        val c = JSONObject()
        for ((k, v) in card) c.put(k, v)
        val n = JSONObject()
        for ((k, v) in nas) n.put(k, v)
        val j = JSONObject().put("password", password).put("networks", networks).put("sort", sortBy.name).put("descending", descending).put("card", c).put("nas", n)
        prefs.edit().putString("all", vault.seal(j.toString())).apply()
    }

    /** Null until the upload settings have been filled in. */
    fun nasLogin() = if (nas["password"].isNullOrEmpty()) null else NasLogin(nas["landscape"]!!, nas["portrait"]!!, nas["user"]!!, nas["password"]!!)
}
