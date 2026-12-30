package android.graphics;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class BitmapFactory { public static class Options { public boolean inJustDecodeBounds; public int outWidth,outHeight; }
 public static Bitmap decodeFile(String p,Options o){ o.outWidth=o.outHeight=-1; try{ java.awt.image.BufferedImage i=javax.imageio.ImageIO.read(new File(p)); o.outWidth=i.getWidth();o.outHeight=i.getHeight(); }catch(Exception e){} return null; } }
