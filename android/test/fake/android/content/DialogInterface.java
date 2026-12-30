package android.content;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public interface DialogInterface { interface OnDismissListener { void onDismiss(DialogInterface d); } interface OnClickListener { void onClick(DialogInterface d,int i); } }
