package android.database;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public interface Cursor extends Closeable { String getString(int i); boolean moveToFirst(); void close(); }
