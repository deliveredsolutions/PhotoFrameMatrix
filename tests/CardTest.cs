// Fills in the real "Prepare SD card" form and writes its file, for the frame app to import.
using System; using System.Reflection; using System.Collections.Generic; using PhotoFrameManager;
static class CardTest { [STAThread] static void Main(string[] a) {
  var f = new CardForm(new Store()); var x = (Fields)typeof(CardForm).GetField("f", BindingFlags.NonPublic | BindingFlags.Instance).GetValue(f);
  x["name"].Text = "Küche 9"; ((System.Windows.Forms.ComboBox)x["orientation"]).SelectedIndex = 1; ((System.Windows.Forms.ComboBox)x["panel"]).SelectedIndex = 2;
  x["nas.username"].Text = "frames"; x["nas.password"].Text = " p,\"\\ü"; x["wifi.ssid"].Text = "Photo Frames"; x["wifi.password"].Text = "12345678";
  CardForm.WriteSetup(a[0], x.Collect(false), Util.FleetKey("test fleet"));
  Console.WriteLine(CardForm.Next("Frame 9") + ", " + CardForm.Next("Hall")); } }
