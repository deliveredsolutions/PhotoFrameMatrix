package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class ScrollView extends FrameLayout { public ScrollView(Context c){super(c);} public void addView(View v){ if(kids.size()>0) throw new IllegalStateException("ScrollView can host only one direct child"); super.addView(v);} }
