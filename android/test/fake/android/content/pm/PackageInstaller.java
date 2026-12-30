package android.content.pm;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class PackageInstaller { public byte[] got; public SessionParams params; public IntentSender answer; public List<SessionInfo> open=new ArrayList<>(); public int abandoned;
 public List<SessionInfo> getMySessions(){return new ArrayList<>(open);} public void abandonSession(int id){open.removeIf(s->s.id==id);abandoned++;} public int createSession(SessionParams p){params=p;SessionInfo s=new SessionInfo();s.id=7;open.add(s);return 7;} public Session openSession(int id){return new Session();}
 public static class SessionInfo { public int id; public int getSessionId(){return id;} }
 public static class SessionParams { public String name; public int action; public SessionParams(int m){} public void setAppPackageName(String n){name=n;} public void setRequireUserAction(int a){action=a;} }
 public class Session implements Closeable { ByteArrayOutputStream o; public OutputStream openWrite(String n,long at,long size){o=new ByteArrayOutputStream();return o;} public void fsync(OutputStream s){} public void commit(IntentSender s){got=o.toByteArray();answer=s;} public void close(){} } }
