package android.view;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public abstract class ViewGroup extends View implements ViewParent,ViewManager { public final List<View> kids=new ArrayList<>(); public ViewGroup(Context c){super(c);}
 public void addView(View v){addView(v,null);} public void addView(View v,LayoutParams p){Handler.main(); if(v.parent!=null) throw new IllegalStateException("The specified child already has a parent."); v.parent=this; v.lp=p; kids.add(v);}
 public static class LayoutParams { public int width,height; public LayoutParams(int w,int h){width=w;height=h;} } public static class MarginLayoutParams extends LayoutParams { public int leftMargin,topMargin,rightMargin,bottomMargin; public MarginLayoutParams(int w,int h){super(w,h);} }  public void removeAllViews(){Handler.main(); for(View v:kids) v.parent=null; kids.clear();} }
