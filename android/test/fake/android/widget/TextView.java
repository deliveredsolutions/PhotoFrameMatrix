package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class TextView extends View { public CharSequence text="",hint; public float size=14; public android.graphics.Typeface face; public boolean single; public int type,minH; public TextView(Context c){super(c);}
 static class E implements android.text.Editable { String s; E(String x){s=x;} public int length(){return s.length();} public char charAt(int i){return s.charAt(i);} public CharSequence subSequence(int a,int b){return s.subSequence(a,b);} public String toString(){return s;} }
 public final void setText(CharSequence t){Handler.main();text=t==null?"":t;} public CharSequence getText(){return text;} public void setTextSize(float s){size=s;} public void setTypeface(android.graphics.Typeface f){face=f;} public void setSingleLine(boolean b){single=b;} public void setTextIsSelectable(boolean b){} public final void setHint(CharSequence h){hint=h;} public void setInputType(int t){type=t;} public void setMinHeight(int h){minH=h;} }
