package android.app.job;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class JobScheduler { public List<JobInfo> l=new java.util.concurrent.CopyOnWriteArrayList<>(); public List<JobInfo> getAllPendingJobs(){return l;} public void cancel(int id){l.removeIf(j->j.id==id);} public int schedule(JobInfo j){l.add(j);return 1;} }
