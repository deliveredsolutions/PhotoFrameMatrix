package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public abstract class AdapterView<T extends Adapter> extends ViewGroup { public OnItemClickListener ic; public OnItemLongClickListener lc; public OnItemSelectedListener sl; public AdapterView(Context c){super(c);}
 public interface OnItemClickListener { void onItemClick(AdapterView<?> p,View v,int i,long id); } public interface OnItemLongClickListener { boolean onItemLongClick(AdapterView<?> p,View v,int i,long id); } public interface OnItemSelectedListener { void onItemSelected(AdapterView<?> p,View v,int i,long id); void onNothingSelected(AdapterView<?> p); }
 public void setOnItemClickListener(OnItemClickListener l){ic=l;} public void setOnItemLongClickListener(OnItemLongClickListener l){lc=l;} public void setOnItemSelectedListener(OnItemSelectedListener l){sl=l;} public Object getItemAtPosition(int i){return null;} }
