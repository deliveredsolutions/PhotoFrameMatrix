package android.util;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class Base64 { public static byte[] decode(String s,int f){return java.util.Base64.getDecoder().decode(s);} public static String encodeToString(byte[] b,int f){return java.util.Base64.getEncoder().encodeToString(b);} }
