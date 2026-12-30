package android.os;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class ParcelFileDescriptor implements Closeable { public RandomAccessFile f; public FileDescriptor getFileDescriptor(){try{return f.getFD();}catch(IOException e){return null;}} public void close() throws IOException{f.close();} }
