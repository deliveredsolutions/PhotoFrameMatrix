package android.content;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public interface SharedPreferences { String getString(String k,String d); Editor edit(); interface Editor { Editor putString(String k,String v); void apply(); } }
