package android.app;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class PendingIntent { public static int flags; IntentSender s=new IntentSender(); public static PendingIntent getBroadcast(Context c,int id,Intent i,int f){flags=f;PendingIntent p=new PendingIntent();p.s.i=i;return p;} public IntentSender getIntentSender(){return s;} }
