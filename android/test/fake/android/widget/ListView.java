package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class ListView extends AdapterView<ListAdapter> { public ListAdapter a; public ListView(Context c){super(c);} public void setAdapter(ListAdapter x){a=x;} }
