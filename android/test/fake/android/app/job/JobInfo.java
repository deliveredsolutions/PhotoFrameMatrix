package android.app.job;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class JobInfo { public int id,net; public long every; public boolean kept; public int getId(){return id;}
 public static class Builder { JobInfo j=new JobInfo(); public Builder(int i,ComponentName c){j.id=i;} public Builder setRequiredNetworkType(int n){j.net=n;return this;} public Builder setPeriodic(long m){j.every=m;return this;} public Builder setPersisted(boolean b){j.kept=b;return this;} public JobInfo build(){return j;} } }
