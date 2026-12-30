package android.net;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class Uri implements android.os.Parcelable { public String name; public String id; public File file; public String getLastPathSegment(){return id;} }
