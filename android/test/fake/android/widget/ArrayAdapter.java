package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class ArrayAdapter<T> extends BaseAdapter { List<T> l; public ArrayAdapter(Context c,int r,List<T> x){l=x;} public int getCount(){return l.size();} public T getItem(int i){return l.get(i);} public long getItemId(int i){return i;} public View getView(int i,View o,ViewGroup p){throw new RuntimeException("no layout");} }
