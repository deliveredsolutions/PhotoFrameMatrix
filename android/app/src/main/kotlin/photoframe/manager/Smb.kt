package photoframe.manager

import java.io.DataInputStream
import java.io.File
import java.io.IOException
import java.net.InetSocketAddress
import java.net.Socket
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.MessageDigest
import java.util.Locale
import javax.crypto.Cipher
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/** The NAS did not answer, or the connection broke: worth trying again later. */
class NasOffline(message: String) : IOException(message)

/** A folder on a NAS, `\\host\share\folder`. */
class NasPath(text: String) {
    private val parts = text.trim().replace('/', '\\').split('\\').filter { it != "" }
    val host: String get() = parts[0]
    val share: String get() = parts[1]
    val folder = parts.drop(2).joinToString("\\")
    init {
        if (parts.size < 2 || !Regex("""[\\/]{2}[^\\/].*""").matches(text.trim()) || ".." in parts)
            throw FrameException("\"$text\" is not a NAS folder. Example: \\\\10.10.1.254\\photoframe\\landscape")
    }
    fun file(name: String) = if (folder == "") name else "$folder\\$name"
}

/**
 * Just enough of SMB 2.0.2 to 3.0.2 to put files on a NAS: NTLMv2 sign-in, every message signed.
 * Android has no SMB support for apps. One request at a time, which is plenty for photos.
 */
class Smb(private val host: String, user: String, password: String) : java.io.Closeable {
    private val socket = Socket()
    private val input: DataInputStream
    private var message = 0L
    private var session = 0L
    private var tree = 0
    private var dialect = 0
    private var signKey: ByteArray? = null
    private var chunk = 65536

    private class Reply(val status: Int, val all: ByteArray) {
        val b = ByteBuffer.wrap(all).order(ByteOrder.LITTLE_ENDIAN)!!
        fun u16(at: Int) = b.getShort(64 + at).toInt() and 0xFFFF
        fun i32(at: Int) = b.getInt(64 + at)
        fun part(off: Int, len: Int): ByteArray { if (off < 64 || len < 0 || off + len > all.size) throw IndexOutOfBoundsException(); return all.copyOfRange(off, off + len) }
    }

    init {
        try {
            socket.soTimeout = 20_000
            socket.connect(InetSocketAddress(host, 445), 5000)
            socket.tcpNoDelay = true
        } catch (e: IOException) { close(); throw NasOffline("The NAS ($host) does not answer") }
        input = DataInputStream(socket.getInputStream().buffered(1 shl 16))
        try { signIn(user, password) } catch (e: Exception) { close(); throw e }
    }

    // ------------------------------------------------------------ messages

    private fun call(command: Int, body: ByteArray): Reply {
        val id = message++
        val m = le(64 + body.size) {
            put(MAGIC); putShort(64); putShort(1); putInt(0); putShort(command.toShort()); putShort(8)
            putInt(if (signKey != null) SIGNED else 0); putInt(0); putLong(id); putInt(0); putInt(tree); putLong(session)
            position(64); put(body)
        }
        signKey?.let { sign(it, m).copyInto(m, 48) }
        try {
            socket.getOutputStream().write(ByteBuffer.allocate(4 + m.size).putInt(m.size).put(m).array())
            while (true) {
                val n = input.readInt()
                if (n < 64 || n > (9 shl 20)) throw IOException("bad length")
                val r = ByteArray(n).also { input.readFully(it) }
                val a = Reply(ByteBuffer.wrap(r).order(ByteOrder.LITTLE_ENDIAN).getInt(8), r)
                if (!r.copyOf(4).contentEquals(MAGIC)) throw FrameException("The NAS answered in a way this app does not understand.")
                if (a.status == PENDING || a.b.getLong(24) != id) continue // "still working on it", or a notice
                signKey?.let { k ->
                    val got = r.copyOfRange(48, 64)
                    r.fill(0, 48, 64)
                    if (a.b.getInt(16) and SIGNED == 0 || !MessageDigest.isEqual(got, sign(k, r)))
                        // An expired session is reported unsigned.
                        throw IOException("not signed")
                }
                return a
            }
        } catch (e: IOException) { throw NasOffline("The connection to the NAS was lost") }
    }

    private fun sign(key: ByteArray, m: ByteArray) =
        if (dialect >= 0x300) cmac(key, m) else mac("HmacSHA256", key, m).copyOf(16)

    private fun signIn(user: String, password: String) {
        val dialects = shortArrayOf(0x202, 0x210, 0x300, 0x302)
        val n = call(0, le(36 + 2 * dialects.size) { putShort(36); putShort(dialects.size.toShort()); putShort(1); putShort(0); putInt(0); put(Crypto.random(16)); putLong(0); dialects.forEach { putShort(it) } })
        if (n.status != 0) throw FrameException("The NAS does not accept SMB 2 or SMB 3.0. Please allow them in its Windows networking settings.")
        dialect = n.u16(4)
        chunk = minOf(65536, n.i32(36), n.i32(32)).coerceAtLeast(4096)

        val flags = 0xA0888215.toInt()
        val hello = le(32) { put(NTLM); putInt(1); putInt(flags) }
        val c = setup(hello)
        if (c.status != MORE) throw problem(c.status, "sign in")
        session = c.b.getLong(40)
        val ch = ByteBuffer.wrap(c.part(c.u16(4), c.u16(6))).order(ByteOrder.LITTLE_ENDIAN)
        // Servers may wrap the answer in SPNEGO; the NTLM message inside is what counts.
        val raw = ch.array(); val at = (0..raw.size - 48).firstOrNull { i -> NTLM.indices.all { raw[i + it] == NTLM[it] } }
            ?: throw FrameException("The NAS does not offer sign-in with user name and password (NTLMv2).")
        val nonce = raw.copyOfRange(at + 24, at + 32)
        val infoLen = ch.getShort(at + 40).toInt() and 0xFFFF; val infoAt = at + ch.getInt(at + 44)
        val info = raw.copyOfRange(infoAt, infoAt + infoLen)

        val domain = user.substringBefore('\\', ""); val name = user.substringAfter('\\')
        val owner = mac("HmacMD5", md4(utf16(password)), utf16(name.uppercase(Locale.ROOT) + domain))
        val mine = Crypto.random(8)
        val blob = le(28 + info.size + 4) { put(1); put(1); position(8); putLong(serverTime(info)); put(mine); putInt(0); put(info) }
        val proof = mac("HmacMD5", owner, nonce, blob)
        val nt = proof + blob
        val d = utf16(domain); val u = utf16(name)
        val answer = le(64 + 24 + nt.size + d.size + u.size) {
            var off = 64
            fun field(len: Int) { putShort(len.toShort()); putShort(len.toShort()); putInt(off); off += len }
            put(NTLM); putInt(3); field(24); field(nt.size); field(d.size); field(u.size); field(0); field(0); putInt(flags)
            put(ByteArray(24)); put(nt); put(d); put(u)
        }
        val r = setup(answer)
        if (r.status != 0) throw problem(r.status, "sign in")
        // Some NAS let unknown users in as "guest", who then cannot write.
        if (r.u16(2) and 3 != 0) throw FrameException(WRONG_LOGIN)
        val key = mac("HmacMD5", owner, proof)
        signKey = if (dialect < 0x300) key
            else mac("HmacSHA256", key, byteArrayOf(0, 0, 0, 1) + "SMB2AESCMAC\u0000".toByteArray() + 0 + "SmbSign\u0000".toByteArray() + byteArrayOf(0, 0, 0, 128.toByte())).copyOf(16)
    }

    private fun setup(token: ByteArray) = call(1, le(24 + token.size) { putShort(25); put(0); put(1); putInt(0); putInt(0); putShort(88); putShort(token.size.toShort()); putLong(0); put(token) })

    private fun serverTime(info: ByteArray): Long {
        val b = ByteBuffer.wrap(info).order(ByteOrder.LITTLE_ENDIAN)
        while (b.remaining() >= 4) {
            val id = b.getShort().toInt(); val len = b.getShort().toInt()
            if (id == 7 && len == 8) return b.getLong()
            if (id == 0 || len > b.remaining()) break
            b.position(b.position() + len)
        }
        return (System.currentTimeMillis() + 11644473600000L) * 10000
    }

    // ------------------------------------------------------------ files

    fun open(share: String) {
        val p = utf16("\\\\$host\\$share")
        val r = call(3, le(8 + p.size) { putShort(9); putShort(0); putShort(72); putShort(p.size.toShort()); put(p) })
        if (r.status != 0) throw problem(r.status, "open the shared folder \"$share\"")
        tree = r.b.getInt(36)
    }

    private inner class Handle(val id: ByteArray, val size: Long) : java.io.Closeable {
        override fun close() { val r = call(6, le(24) { putShort(24); putShort(0); putInt(0); put(id) }); if (r.status != 0) throw problem(r.status, "finish writing") }
    }

    private fun create(path: String, access: Int, disposition: Int, options: Int): Pair<Int, Handle?> {
        val n = utf16(path)
        val r = call(5, le(56 + maxOf(n.size, 1)) {
            putShort(57); put(0); put(0); putInt(2); putLong(0); putLong(0); putInt(access); putInt(0x80); putInt(7); putInt(disposition); putInt(options)
            putShort(120); putShort(n.size.toShort()); putInt(0); putInt(0); put(n)
        })
        return r.status to if (r.status == 0) Handle(r.part(128, 16), r.b.getLong(112)) else null
    }

    /** Fails unless files can be added to this folder. */
    fun checkFolder(p: NasPath) {
        val (s, h) = create(p.folder, 0x80 or 2, 1, 1)
        if (h == null) throw problem(s, "add photos to \"${p.share}${if (p.folder == "") "" else "\\" + p.folder}\"")
        h.close()
    }

    private fun sameContent(h: Handle, file: File): Boolean {
        if (h.size != file.length()) return false
        file.inputStream().buffered(1 shl 17).use { s ->
            val d = DataInputStream(s); var at = 0L
            while (at < h.size) {
                val n = minOf(chunk.toLong(), h.size - at).toInt()
                val r = call(8, le(49) { putShort(49); put(80); put(0); putInt(n); putLong(at); put(h.id); putInt(1); putInt(0); putInt(0); putShort(0); putShort(0) })
                if (r.status != 0) return false
                val got = r.part(r.b.get(66).toInt() and 255, r.i32(4))
                val want = ByteArray(got.size).also { d.readFully(it) }
                if (got.isEmpty() || !got.contentEquals(want)) return false
                at += got.size
            }
        }
        return true
    }

    /**
     * Puts `file` into the folder without ever overwriting anything: a different file of the same name makes this one
     * "name (2)". Returns the name used, or null if this very photo was already there. It is written under a temporary
     * name, which the frames ignore, and only renamed when complete.
     */
    fun put(file: File, p: NasPath, name: String, temp: String, progress: (Long) -> Unit = {}): String? {
        var n = 1
        var target = name
        fun nextFree(): Boolean { // false: already there
            while (true) {
                val (s, h) = create(p.file(target), 0x80 or 1, 1, 0x40)
                if (s == NOT_FOUND) return true
                if (s == NO_PATH) throw problem(s, "open \"${p.folder}\"")
                if (h != null && h.use { sameContent(it, file) }) return false
                if (++n > 999) throw FrameException("There are too many files called \"$name\" on the NAS.")
                target = name.substringBeforeLast('.') + " ($n)." + name.substringAfterLast('.')
            }
        }
        if (!nextFree()) return null
        // Overwriting is right here: only an earlier, interrupted attempt of this phone uses the temporary name.
        val (s, h) = create(p.file(temp), 0x10000 or 0x100 or 0x80 or 2, 5, 0x40)
        if (h == null) throw problem(s, "write to \"${p.share}\\${p.folder}\"")
        h.use {
            file.inputStream().use { f ->
                val b = ByteArray(chunk); var at = 0L
                while (true) {
                    val k = f.read(b); if (k < 0) break
                    val r = call(9, le(48 + k) { putShort(49); putShort(112); putInt(k); putLong(at); put(h.id); putInt(0); putInt(0); putShort(0); putShort(0); putInt(0); put(b, 0, k) })
                    if (r.status != 0) throw problem(r.status, "write to the NAS")
                    if (r.i32(4) != k) throw NasOffline("The NAS did not take the whole photo")
                    at += k; progress(at)
                }
            }
            // The NAS here is often switched off: have it put the photo on disk before it counts as delivered.
            call(7, le(24) { putShort(24); putShort(0); putInt(0); put(h.id) }).let { if (it.status != 0) throw problem(it.status, "store the photo") }
            while (true) {
                val t = utf16(p.file(target))
                val r = call(17, le(32 + 20 + t.size) { putShort(33); put(1); put(10); putInt(20 + t.size); putShort(96); putShort(0); putInt(0); put(h.id); put(ByteArray(16)); putInt(t.size); put(t) })
                if (r.status == 0) break
                if (r.status != EXISTS) throw problem(r.status, "name the photo")
                if (!nextFree()) { remove(h); return null }
            }
        }
        return target
    }

    private fun remove(h: Handle) { call(17, le(33) { putShort(33); put(1); put(13); putInt(1); putShort(96); putShort(0); putInt(0); put(h.id); put(1) }) }

    override fun close() = try { socket.close() } catch (e: IOException) { }

    private fun problem(status: Int, what: String): Exception = when (status) {
        0xC000006D.toInt(), 0xC000006A.toInt(), 0xC0000064.toInt(), 0xC000006E.toInt() -> FrameException(WRONG_LOGIN)
        0xC0000072.toInt(), 0xC0000234.toInt(), 0xC0000071.toInt(), 0xC0000224.toInt() -> FrameException("This NAS user is disabled or locked, or its password has expired.")
        0xC0000022.toInt() -> FrameException("This NAS user may not $what. Give it read and write access on the NAS.")
        0xC00000CC.toInt() -> FrameException("The NAS cannot $what: there is no such shared folder.")
        NOT_FOUND, NO_PATH, 0xC0000103.toInt() -> FrameException("The NAS cannot $what: the folder does not exist.")
        0xC000007F.toInt(), 0xC0000044.toInt() -> FrameException("The NAS is full.")
        // The session or the network went away; a new connection will do.
        0xC0000203.toInt(), 0xC000035C.toInt(), 0xC00000C9.toInt(), 0xC000020C.toInt(), 0xC0000205.toInt() -> NasOffline("The connection to the NAS was lost")
        else -> FrameException("The NAS could not $what (error %08X).".format(status))
    }

    companion object {
        private val MAGIC = byteArrayOf(0xFE.toByte(), 'S'.code.toByte(), 'M'.code.toByte(), 'B'.code.toByte())
        private val NTLM = "NTLMSSP\u0000".toByteArray()
        private const val SIGNED = 8
        private const val PENDING = 0x103
        private const val MORE = 0xC0000016.toInt()
        private const val NOT_FOUND = 0xC0000034.toInt()
        private const val NO_PATH = 0xC000003A.toInt()
        private const val EXISTS = 0xC0000035.toInt()
        private const val WRONG_LOGIN = "The NAS refused the user name or password."

        private fun le(size: Int, f: ByteBuffer.() -> Unit): ByteArray = ByteBuffer.allocate(size).order(ByteOrder.LITTLE_ENDIAN).apply(f).array()
        private fun utf16(s: String) = s.toByteArray(Charsets.UTF_16LE)
        private fun mac(kind: String, key: ByteArray, vararg data: ByteArray): ByteArray = Mac.getInstance(kind).run { init(SecretKeySpec(key, kind)); data.forEach { update(it) }; doFinal() }

        fun cmac(key: ByteArray, m: ByteArray): ByteArray {
            val aes = Cipher.getInstance("AES/CBC/NoPadding").apply { init(Cipher.ENCRYPT_MODE, SecretKeySpec(key, "AES"), javax.crypto.spec.IvParameterSpec(ByteArray(16))) }
            fun twice(b: ByteArray) = ByteArray(16) { i -> ((b[i].toInt() shl 1) or (if (i < 15) (b[i + 1].toInt() and 255) ushr 7 else 0) xor (if (i == 15 && b[0] < 0) 0x87 else 0)).toByte() }
            val k1 = twice(aes.doFinal(ByteArray(16)))
            val whole = m.isNotEmpty() && m.size % 16 == 0
            val padded = if (whole) m.copyOf() else m.copyOf((m.size / 16 + 1) * 16).also { it[m.size] = 0x80.toByte() }
            val k = if (whole) k1 else twice(k1)
            for (i in 0 until 16) { val at = padded.size - 16 + i; padded[at] = (padded[at].toInt() xor k[i].toInt()).toByte() }
            return aes.doFinal(padded).let { it.copyOfRange(it.size - 16, it.size) }
        }

        /** Android does not offer MD4, which NTLM needs for the first step. */
        fun md4(m: ByteArray): ByteArray {
            val p = m.copyOf((m.size + 8) / 64 * 64 + 64).also { it[m.size] = 0x80.toByte() }
            val b = ByteBuffer.wrap(p).order(ByteOrder.LITTLE_ENDIAN)
            b.putLong(p.size - 8, m.size * 8L)
            val h = intArrayOf(0x67452301, 0xEFCDAB89.toInt(), 0x98BADCFE.toInt(), 0x10325476)
            for (block in p.indices step 64) {
                val x = IntArray(16) { b.getInt(block + 4 * it) }
                val s = h.copyOf()
                fun step(i: Int, f: Int, k: Int, add: Int, shift: Int) { val a = (4 - i % 4) % 4; s[a] = Integer.rotateLeft(s[a] + f + x[k] + add, shift) }
                for (i in 0 until 48) {
                    val a = (4 - i % 4) % 4; val y = s[(a + 1) % 4]; val z = s[(a + 2) % 4]; val w = s[(a + 3) % 4]
                    when (i / 16) {
                        0 -> step(i, (y and z) or (y.inv() and w), i, 0, intArrayOf(3, 7, 11, 19)[i % 4])
                        1 -> step(i, (y and z) or (y and w) or (z and w), (i % 4) * 4 + (i - 16) / 4, 0x5A827999, intArrayOf(3, 5, 9, 13)[i % 4])
                        else -> step(i, y xor z xor w, intArrayOf(0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15)[i - 32], 0x6ED9EBA1, intArrayOf(3, 9, 11, 15)[i % 4])
                    }
                }
                for (i in 0 until 4) h[i] += s[i]
            }
            return le(16) { h.forEach { putInt(it) } }
        }
    }
}
