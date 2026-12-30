package android.os;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class Bundle { public final Map<String,Object> m=new HashMap<>(); public String getString(String k){return (String)m.get(k);} public void putString(String k,String v){m.put(k,v);} public ArrayList<String> getStringArrayList(String k){return (ArrayList<String>)m.get(k);} public void putStringArrayList(String k,ArrayList<String> v){m.put(k,v);} }
