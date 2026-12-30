package android.view;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class View { public Context ctx; public Object tag; public float alpha=1; public android.graphics.drawable.Drawable bg; public int bgColor,vis; public CharSequence desc; public int[] pad=new int[4]; public OnClickListener click; public ViewGroup.LayoutParams lp; public ViewGroup parent; public boolean enabled=true;
 public interface OnClickListener { void onClick(View v); }
 public View(Context c){Handler.main();ctx=c;} public Object getTag(){return tag;} public void setTag(Object o){tag=o;} public void setAlpha(float a){Handler.main();alpha=a;} public void setBackground(android.graphics.drawable.Drawable d){Handler.main();bg=d;} public void setBackgroundColor(int c){Handler.main();bgColor=c;}
 public void setContentDescription(CharSequence d){desc=d;} public int getVisibility(){return vis;} public void setVisibility(int v){Handler.main();vis=v;} public void setPadding(int l,int t,int r,int b){pad=new int[]{l,t,r,b};} public void setOnClickListener(OnClickListener l){click=l;} public void setFitsSystemWindows(boolean b){}  public Context getContext(){return ctx;} public android.content.res.Resources getResources(){return ctx.getResources();} }
