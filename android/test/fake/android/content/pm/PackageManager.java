package android.content.pm;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class PackageManager { public PackageInfo info=new PackageInfo(); public PackageInstaller in=new PackageInstaller(); public PackageInfo getPackageInfo(String n,int f){return info;} public PackageInstaller getPackageInstaller(){return in;} }
