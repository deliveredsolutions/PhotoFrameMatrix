package android.os;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class Handler { static final java.util.concurrent.ScheduledThreadPoolExecutor Q=new java.util.concurrent.ScheduledThreadPoolExecutor(1,r->{Thread t=new Thread(r,"main");t.setDaemon(true);return t;});
 public static volatile Throwable crash; static final Map<Runnable,java.util.concurrent.Future<?>> W=new java.util.concurrent.ConcurrentHashMap<>();
 public static void main(){ if(!Thread.currentThread().getName().equals("main")) throw new IllegalStateException("user interface touched from "+Thread.currentThread().getName()); }
 public static void later(Runnable r){new Handler(null).post(r);} public Handler(Looper l){} public final boolean post(Runnable r){return postDelayed(r,0);}
 public final boolean postDelayed(Runnable r,long ms){ W.put(r,Q.schedule(()->{ try{r.run();}catch(Throwable t){ if(crash==null){crash=t;t.printStackTrace();} } },ms,java.util.concurrent.TimeUnit.MILLISECONDS)); return true; }
 public final void removeCallbacks(Runnable r){ java.util.concurrent.Future<?> f=W.remove(r); if(f!=null) f.cancel(false);} }
