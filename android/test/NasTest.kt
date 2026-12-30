// Sends photos to a real Samba server. Start it with nas.sh. Arguments: folder that Samba shares as "photoframe".
import photoframe.manager.*
import java.io.File
import kotlin.system.exitProcess

var bad = 0
fun check(what: String, ok: Boolean, info: Any? = "") { println((if (ok) "PASS " else "FAIL ") + what + "  " + info); if (!ok) bad++ }
fun fails(f: () -> Unit): String = try { f(); "no error" } catch (e: Exception) { "${e.javaClass.simpleName}: ${e.message}" }

fun main(a: Array<String>) {
    val nas = File(a[0]); val H = "127.0.0.1"
    fun login(u: String = "phone", p: String = "schön geheim", l: String = "\\\\$H\\photoframe\\landscape", q: String = "\\\\$H\\photoframe\\portrait") = NasLogin(l, q, u, p)
    fun hex(s: String) = Crypto.hex(Smb.md4(s.toByteArray()))
    check("MD4 (RFC 1320)", hex("") == "31d6cfe0d16ae931b73c59d7e0c089c0" && hex("abc") == "a448017aaf21d8525fc10ae87aa6729d" && hex("1234567890".repeat(8)) == "e33b4ddc9c38f2199c3e7b164fcc0536")
    val k = "2b7e151628aed2a6abf7158809cf4f3c".chunked(2).map { it.toInt(16).toByte() }.toByteArray()
    val m = "6bc1bee22e409f96e93d7e117393172aae2d8a571e03ac9c9eb76fac45af8e5130c81c46a35ce411".chunked(2).map { it.toInt(16).toByte() }.toByteArray()
    check("AES-CMAC (RFC 4493)", listOf(0, 16, 40).map { Crypto.hex(Smb.cmac(k, m.copyOf(it))).take(8) } == listOf("bb1d6929", "070a16b4", "dfa66747"))
    if (a.getOrNull(1) == "crypto") exitProcess(bad)

    check("folders accept a good login", fails { login().check() } == "no error", fails { login().check() })
    check("wrong password", "refused the user name" in fails { login(p = "nope nope").check() })
    check("unknown user", "refused the user name" in fails { login(u = "nobody else").check() })
    check("read-only user is told so", "read and write" in fails { login(u = "frames", p = "read only").check() }, fails { login(u = "frames", p = "read only").check() })
    check("missing share", "no such shared" in fails { login(l = "\\\\$H\\other\\x").check() }, fails { login(l = "\\\\$H\\other\\x").check() })
    check("missing folder", "does not exist" in fails { login(l = "\\\\$H\\photoframe\\nix").check() }, fails { login(l = "\\\\$H\\photoframe\\nix").check() })
    check("NAS off", fails { login(l = "\\\\10.255.255.1\\photoframe").check() }.startsWith("NasOffline"))
    for (p in listOf("photoframe\\landscape", "\\\\nas", "\\\\nas\\s\\..\\x", "")) check("not a folder", "is not a NAS folder" in fails { NasPath(p) }, p)
    check("forward slashes", NasPath("//nas/a/b/c").let { it.host == "nas" && it.share == "a" && it.folder == "b\\c" })

    val T = PhotoType::fileName
    check("names", listOf(T("IMG_1.JPG", "jpg"), T("a:b?.jpeg", "jpg"), T(".hidden.jpg", "jpg"), T("@x.jpg", "jpg"), T("photo.jpg", "heic"), T("", "png"), T("1000012", "webp"), T("x".repeat(300) + ".jpg", "jpg").length, T("a. .jpg", "jpg"))
        == listOf("IMG_1.JPG", "a_b_.jpeg", "hidden.jpg", "x.jpg", "photo.jpg.heic", "photo.png", "1000012.webp", 124, "a.jpg"))

    val tmp = File("/tmp/pf-out").apply { deleteRecursively(); mkdirs() }; val box = Outbox(File(tmp, "box")); val r = java.util.Random(1)
    fun photo(size: Int) = File(tmp, "new").apply { writeBytes(ByteArray(size).also { r.nextBytes(it) }) }
    fun add(b: ByteArray, name: String, kind: String) { File(tmp, "new").writeBytes(b); box.add(File(tmp, "new"), name, kind) }
    val sizes = listOf(0, 1, 65535, 65536, 65537, 5_000_000); val content = sizes.map { photo(it).readBytes() }
    content.forEachIndexed { i, b -> add(b, "Größe 📷 $i.jpg", if (i % 2 == 0) "landscape" else "portrait") }
    val t = System.nanoTime(); val o = box.send(login()); val ms = (System.nanoTime() - t) / 1_000_000
    check("six photos sent", o.sent == 6 && o.known == 0 && o.problem == null && box.items().isEmpty(), "${o.problem} $ms ms")
    check("content is identical", content.withIndex().all { (i, b) -> File(nas, (if (i % 2 == 0) "landscape" else "portrait") + "/Größe 📷 $i.jpg").let { it.exists() && it.readBytes().contentEquals(b) } })
    add(content[5], "Größe 📷 5.jpg", "portrait"); add(content[4], "Größe 📷 5.jpg", "portrait"); val o2 = box.send(login())
    check("same photo again is recognised, another of that name is kept beside it", o2.known == 1 && o2.sent == 1 && File(nas, "portrait/Größe 📷 5 (2).jpg").readBytes().contentEquals(content[4]) && File(nas, "portrait/Größe 📷 5.jpg").length() == 5_000_000L, "${o2.sent} ${o2.known} ${o2.problem}")
    check("nothing left over on the NAS", nas.walk().none { it.name.endsWith(".part") }, nas.walk().filter { it.isFile }.map { it.name }.toList())

    repeat(6) { add(ByteArray(30_000_000).also { r.nextBytes(it) }, "big$it.jpg", "landscape") }
    val started = java.util.concurrent.CountDownLatch(3); val killer = Thread { started.await(); Thread.sleep(20); ProcessBuilder("sh", "-c", "pkill -9 smbd").start().waitFor() }; killer.start()
    val o3 = box.send(login()) { _, _ -> started.countDown() }; killer.join()
    check("NAS switched off half-way: photos stay on the phone", o3.offline && box.items().size == 6 - o3.sent && box.items().isNotEmpty(), "${o3.sent} sent, ${box.items().size} waiting: ${o3.problem}")
    check("off altogether", box.send(login()).let { it.offline && it.sent == 0 && "does not answer" in it.problem!! })
    check("half a photo is not visible to the frames", File(nas, "landscape").list()!!.filter { it.endsWith(".part") }.all { it.startsWith(".") }, File(nas, "landscape").list()!!.toList())
    ProcessBuilder("sh", "-c", a[1]).inheritIO().start().waitFor(); Thread.sleep(1500)
    val o4 = box.send(login())
    check("back on: the rest arrives, nothing half-done remains", o4.problem == null && box.items().isEmpty() && (0..5).all { File(nas, "landscape/big$it.jpg").length() == 30_000_000L } && nas.walk().none { it.name.endsWith(".part") }, "${o4.sent} ${o4.problem}")
    add(content[1], "x.jpg", "landscape"); val o5 = box.send(login(p = "changed")); check("changed password: kept, with the reason", !o5.offline && box.items().size == 1 && "refused" in o5.problem!!)
    println(if (bad == 0) "ALL PASSED" else "$bad FAILED"); exitProcess(bad)
}
