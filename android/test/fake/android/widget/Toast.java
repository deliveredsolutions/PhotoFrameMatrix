package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class Toast { public static final List<String> shown=new ArrayList<>(); String t; public static Toast makeText(Context c,CharSequence s,int d){Toast t=new Toast();t.t=s.toString();return t;} public void show(){shown.add(t);} }
