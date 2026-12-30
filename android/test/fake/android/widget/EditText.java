package android.widget;
import java.util.*; import java.io.*; import android.content.*; import android.view.*; import android.widget.*; import android.app.*; import android.os.*;

public class EditText extends TextView { public EditText(Context c){super(c);size=18;} public android.text.Editable getText(){return new E(text.toString());} }
