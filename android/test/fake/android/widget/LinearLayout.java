package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class LinearLayout extends ViewGroup { public int o; public LinearLayout(Context c){super(c);} public void setOrientation(int x){o=x;} public static class LayoutParams extends ViewGroup.MarginLayoutParams { public float weight; public LayoutParams(int w,int h){super(w,h);} public LayoutParams(int w,int h,float k){super(w,h);weight=k;} }  public void setGravity(int g){} public void setBaselineAligned(boolean b){} }
