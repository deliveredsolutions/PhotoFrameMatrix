package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

/** Rows above the first item count as positions, as on Android. */
public class ListView extends AdapterView<ListAdapter> { public ListAdapter a; public final List<View> heads=new ArrayList<>(); public ListView(Context c){super(c);} public void addHeaderView(View v,Object o,boolean s){heads.add(v);} public void setAdapter(ListAdapter x){a=x;}
 public Object getItemAtPosition(int i){ return i<heads.size()?null:a.getItem(i-heads.size()); } public void setDivider(android.graphics.drawable.Drawable d){} public void setSelector(android.graphics.drawable.Drawable d){} public void setSelection(int i){} }
