package android.content.res;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class Resources { android.util.DisplayMetrics d=new android.util.DisplayMetrics(); public android.util.DisplayMetrics getDisplayMetrics(){return d;}  public int getIdentifier(String n,String t,String p){ if(!new File("app/src/main/res/"+t+"/"+n+".xml").exists()) throw new IllegalStateException("no such picture: "+n); return 1; } }
