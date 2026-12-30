package android.content;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class ContentResolver { public String savedName="frame-setup.json";
 public final InputStream openInputStream(android.net.Uri u) throws FileNotFoundException { return new FileInputStream(u.file); }
 public final ParcelFileDescriptor openFileDescriptor(android.net.Uri u,String m) throws FileNotFoundException { try{ ParcelFileDescriptor p=new ParcelFileDescriptor(); p.f=new RandomAccessFile(u.file,"rw"); if(m.contains("t")) p.f.setLength(0); return p; }catch(IOException e){throw new FileNotFoundException();} }
 public final android.database.Cursor query(android.net.Uri u,String[] a,String b,String[] c,String d){ return new android.database.Cursor(){ public String getString(int i){return u.name!=null?u.name:savedName;} public boolean moveToFirst(){return true;} public void close(){} }; } }
