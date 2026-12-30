package android.content;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class ClipData { public List<android.net.Uri> l=new ArrayList<>(); public int getItemCount(){return l.size();} public Item getItemAt(int i){Item r=new Item();r.u=l.get(i);return r;} public static class Item { android.net.Uri u; public android.net.Uri getUri(){return u;} } }
