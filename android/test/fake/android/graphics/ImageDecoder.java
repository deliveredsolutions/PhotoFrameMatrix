package android.graphics;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

/** Like the real one: turns the size as the EXIF orientation says, and complains about files it cannot read. */
public final class ImageDecoder { public static class Source { File f; } public static class ImageInfo { android.util.Size s; public android.util.Size getSize(){return s;} } public interface OnHeaderDecodedListener { void onHeaderDecoded(ImageDecoder d,ImageInfo i,Source s); }
 public static Source createSource(File f){Source s=new Source();s.f=f;return s;}
 public static Bitmap decodeBitmap(Source s,OnHeaderDecodedListener l) throws IOException { java.awt.image.BufferedImage b=javax.imageio.ImageIO.read(s.f); if(b==null) throw new IOException("unimplemented"); boolean t=new android.media.ExifInterface(s.f.getPath()).getAttributeInt("Orientation",0)>=5; ImageInfo i=new ImageInfo(); i.s=t?new android.util.Size(b.getHeight(),b.getWidth()):new android.util.Size(b.getWidth(),b.getHeight()); l.onHeaderDecoded(new ImageDecoder(),i,s); throw new IOException("the app should have left by now"); } }
