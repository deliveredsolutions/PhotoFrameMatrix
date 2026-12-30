package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public abstract class AbsSpinner extends AdapterView<SpinnerAdapter> { public SpinnerAdapter a; public int sel; public AbsSpinner(Context c){super(c);} public void setAdapter(SpinnerAdapter x){a=x;} public int getSelectedItemPosition(){return sel;} public void setSelection(int i){Handler.main(); if(i<0||i>=a.getCount()) throw new IndexOutOfBoundsException("spinner "+i); sel=i; new Handler(null).post(()->{ if(sl!=null) sl.onItemSelected(this,null,sel,sel); }); } }
