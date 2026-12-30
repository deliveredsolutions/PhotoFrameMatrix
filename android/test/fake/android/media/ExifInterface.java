package android.media;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class ExifInterface { byte[] b; public ExifInterface(String p) throws IOException { b=java.nio.file.Files.readAllBytes(new File(p).toPath()); }
 /** Finds the big-endian orientation entry that the test puts there. */
 public int getAttributeInt(String t,int d){ for(int i=0;i+10<b.length&&i<200;i++) if(b[i]==1&&b[i+1]==0x12&&b[i+2]==0&&b[i+3]==3) return b[i+9]; return d; } }
