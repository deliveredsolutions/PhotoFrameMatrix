package android.app;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class Dialog implements DialogInterface { public static final List<AlertDialog> open=new java.util.concurrent.CopyOnWriteArrayList<>(); DialogInterface.OnDismissListener dl; public void setOnDismissListener(DialogInterface.OnDismissListener l){dl=l;} public void show(){} public void dismiss(){} }
