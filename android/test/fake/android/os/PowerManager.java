package android.os;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class PowerManager { public static int held; public WakeLock newWakeLock(int f,String t){return new WakeLock();} public final class WakeLock { boolean h; public void acquire(long ms){h=true;held++;} public boolean isHeld(){return h;} public void release(){if(!h) throw new RuntimeException("under-locked");h=false;held--;} } }
