package android.graphics;
/** Only for the compiler: added in Android 9, newer than the android.jar used here. The phone brings the real one. */
public final class ImageDecoder {
    public static class Source { }
    public static class ImageInfo { public android.util.Size getSize() { throw new RuntimeException(); } }
    public interface OnHeaderDecodedListener { void onHeaderDecoded(ImageDecoder d, ImageInfo i, Source s); }
    public static Source createSource(java.io.File f) { throw new RuntimeException(); }
    public static Bitmap decodeBitmap(Source s, OnHeaderDecodedListener l) throws java.io.IOException { throw new RuntimeException(); }
}
