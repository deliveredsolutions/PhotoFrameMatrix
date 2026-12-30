package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public interface Adapter { int getCount(); Object getItem(int i); long getItemId(int i); View getView(int i,View o,ViewGroup p); }
