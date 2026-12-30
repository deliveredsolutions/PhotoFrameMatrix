package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public abstract class BaseAdapter implements ListAdapter,SpinnerAdapter { public int changes; public void notifyDataSetChanged(){Handler.main();changes++;} public View getDropDownView(int i,View o,ViewGroup p){return getView(i,o,p);} }
