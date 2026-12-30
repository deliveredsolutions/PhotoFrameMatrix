package android.app.job;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public abstract class JobService extends Service { public int finished; public abstract boolean onStartJob(JobParameters p); public abstract boolean onStopJob(JobParameters p); public final void jobFinished(JobParameters p,boolean again){finished++;} }
