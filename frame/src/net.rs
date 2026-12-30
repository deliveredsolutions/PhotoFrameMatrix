//! Brings up Wi-Fi (and Ethernet, if a cable is plugged in) and keeps it up.
use crate::{config::{Config, Wifi}, log, util};
use hmac::Hmac;
use std::ffi::CStr;
use std::net::Ipv4Addr;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Duration;

#[derive(Default, Clone)]
pub struct NetState {
    pub ip: String,
    pub ssid: String,
    pub signal: String,
}

pub static STATE: Mutex<NetState> = Mutex::new(NetState { ip: String::new(), ssid: String::new(), signal: String::new() });

pub struct Iface {
    pub name: String,
    pub ip: Ipv4Addr,
    pub broadcast: Ipv4Addr,
}

pub fn interfaces() -> Vec<Iface> {
    let mut out = vec![];
    unsafe {
        let mut head = std::ptr::null_mut();
        if libc::getifaddrs(&mut head) != 0 {
            return out;
        }
        let mut p = head;
        while !p.is_null() {
            let i = &*p;
            let up = i.ifa_flags & libc::IFF_UP as u32 != 0 && i.ifa_flags & libc::IFF_LOOPBACK as u32 == 0;
            if up && !i.ifa_addr.is_null() && !i.ifa_netmask.is_null()
                && (*i.ifa_addr).sa_family == libc::AF_INET as u16
            {
                let v4 = |s: *mut libc::sockaddr| u32::from_be((*(s as *const libc::sockaddr_in)).sin_addr.s_addr);
                let (ip, mask) = (v4(i.ifa_addr), v4(i.ifa_netmask));
                out.push(Iface {
                    name: CStr::from_ptr(i.ifa_name).to_string_lossy().into(),
                    ip: ip.into(),
                    broadcast: (ip | !mask).into(),
                });
            }
            p = i.ifa_next;
        }
        libc::freeifaddrs(head);
    }
    out
}

fn wpa_network(w: &Wifi, priority: u32) -> String {
    if w.ssid.is_empty() {
        return String::new();
    }
    let ssid = util::hex(w.ssid.as_bytes());
    let key = if w.password.is_empty() {
        "key_mgmt=NONE".into()
    } else {
        // Pre-computing the key avoids every quoting problem in the password.
        let mut k = [0u8; 32];
        pbkdf2::pbkdf2::<Hmac<sha1::Sha1>>(w.password.as_bytes(), w.ssid.as_bytes(), 4096, &mut k)
            .expect("any key length is valid");
        format!("key_mgmt=WPA-PSK\n psk={}", util::hex(&k))
    };
    format!("network={{\n ssid={ssid}\n scan_ssid=1\n {key}\n priority={priority}\n}}\n")
}

pub fn wpa_conf(c: &Config) -> String {
    let mut s = format!("ctrl_interface=/run/wpa\nupdate_config=0\ncountry={}\n", c.country);
    s += &wpa_network(&c.wifi, 10);
    if c.wifi_previous != c.wifi {
        s += &wpa_network(&c.wifi_previous, 1);
    }
    s
}

fn quiet(cmd: &str, args: &[&str]) -> Option<Child> {
    Command::new(cmd).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| log!("{cmd}: {e}")).ok()
}

fn output(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd).args(args).stdin(Stdio::null()).stderr(Stdio::null()).output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default()
}

fn stop(c: &mut Option<Child>) {
    if let Some(mut c) = c.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
}

struct Port {
    name: String,
    wifi: bool,
    wpa: Option<Child>,
    dhcp: Option<Child>,
    carrier: bool,
}

/// "iw" prints everything that is not plain ASCII as \xNN.
fn unescape(s: &str) -> String {
    let (b, mut out, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() {
        let code = s.get(i + 2..i + 4).filter(|_| b[i..].starts_with(b"\\x")).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 4 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn refresh_state(ports: &[Port]) {
    let ifs = interfaces();
    let mut st = NetState::default();
    for p in ports {
        if let Some(i) = ifs.iter().find(|i| i.name == p.name) {
            if st.ip.is_empty() {
                st.ip = i.ip.to_string();
            }
            if p.wifi {
                for l in output("iw", &["dev", &p.name, "link"]).lines().map(str::trim) {
                    if let Some(v) = l.strip_prefix("SSID: ") {
                        st.ssid = unescape(v);
                    }
                    if let Some(v) = l.strip_prefix("signal: ") {
                        st.signal = v.into();
                    }
                }
            }
        }
    }
    let mut g = STATE.lock().unwrap();
    if g.ip != st.ip {
        log!("network: ip={} ssid={}", if st.ip.is_empty() { "none" } else { &st.ip }, st.ssid);
    }
    *g = st;
}

/// Connected with the first entry of wpa_conf(), i.e. the configured network, not the fallback?
fn on_configured_network(port: &str) -> bool {
    let s = output("wpa_cli", &["-p", "/run/wpa", "-i", port, "status"]);
    s.lines().any(|l| l == "id=0") && s.lines().any(|l| l == "wpa_state=COMPLETED")
}

/// Runs forever. `cfg` is polled, so a Wi-Fi change takes effect without a reboot.
/// `works` is told about a network once it was joined and handed out an address.
pub fn run(cfg: impl Fn() -> Config, works: impl Fn(&Wifi)) {
    if std::env::var_os("PF_NET").is_none() {
        // Tests and development: the network is managed from outside.
        loop {
            if let Some(i) = interfaces().first() {
                STATE.lock().unwrap().ip = i.ip.to_string();
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    // A restarted app must not leave a second set of helpers running.
    for p in ["wpa_supplicant", "udhcpc"] {
        let _ = Command::new("killall").arg(p).stderr(Stdio::null()).status();
    }
    let mut ports: Vec<Port> = vec![];
    let mut active = None;
    loop {
        for e in std::fs::read_dir("/sys/class/net").into_iter().flatten().flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            let ether = util::read_trim(&format!("/sys/class/net/{name}/type")).as_deref() == Some("1");
            if ether && !name.starts_with("hwsim") && !ports.iter().any(|p| p.name == name) {
                let wifi = e.path().join("wireless").exists() || e.path().join("phy80211").exists();
                let _ = Command::new("ip").args(["link", "set", &name, "up"]).status();
                log!("network interface {name}{}", if wifi { " (Wi-Fi)" } else { "" });
                ports.push(Port { name, wifi, wpa: None, dhcp: None, carrier: false });
            }
        }
        let c = cfg();
        let want = Some((c.wifi.clone(), c.country.clone()));
        let changed = want != active;
        if changed {
            active = want;
            if let Err(e) = util::write_atomic(std::path::Path::new("/run/wpa.conf"), wpa_conf(&c).as_bytes()) {
                log!("wpa.conf: {e}");
            }
        }
        for p in ports.iter_mut() {
            if p.wifi {
                if changed {
                    stop(&mut p.wpa);
                }
                let dead = p.wpa.as_mut().is_none_or(|w| matches!(w.try_wait(), Ok(Some(_)) | Err(_)));
                if dead && !c.wifi.ssid.is_empty() {
                    log!("joining Wi-Fi '{}'", c.wifi.ssid);
                    let _ = Command::new("iw").args(["reg", "set", &c.country]).status();
                    p.wpa = quiet("wpa_supplicant", &["-D", "nl80211", "-i", &p.name, "-c", "/run/wpa.conf"]);
                    // Power saving makes the radio sleep through broadcasts from other frames.
                    let _ = Command::new("iw").args(["dev", &p.name, "set", "power_save", "off"])
                        .stderr(Stdio::null()).status();
                }
            }
            let carrier = util::read_trim(&format!("/sys/class/net/{}/carrier", p.name)).as_deref() == Some("1");
            if carrier != p.carrier {
                p.carrier = carrier;
                stop(&mut p.dhcp);
                // A different network needs a different address.
                let _ = Command::new("ip").args(["addr", "flush", "dev", &p.name]).status();
            }
            let dead = p.dhcp.as_mut().is_none_or(|d| matches!(d.try_wait(), Ok(Some(_)) | Err(_)));
            if carrier && dead {
                let host: String = c.name.chars().map(|x| if x.is_ascii_alphanumeric() { x } else { '-' }).collect();
                p.dhcp = quiet("udhcpc", &["-f", "-i", &p.name, "-t", "4", "-T", "2", "-A", "5",
                                           "-s", "/etc/udhcpc.sh", "-x", &format!("hostname:{host}")]);
            }
        }
        refresh_state(&ports);
        if c.wifi_previous != c.wifi && !changed {
            let ifs = interfaces();
            if ports.iter().any(|p| p.wifi && ifs.iter().any(|i| i.name == p.name) && on_configured_network(&p.name)) {
                works(&c.wifi);
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn psk_matches_the_ieee_test_vector() {
        let w = Wifi { ssid: "IEEE".into(), password: "password".into() };
        let n = wpa_network(&w, 1);
        assert!(n.contains("psk=f42c6fc52df0ebef9ebb4b90b38a5f902e83fe1b135a70e23aed762e9710a12e"));
        assert!(n.contains("ssid=49454545"));
    }
    #[test]
    fn network_names_are_readable() {
        assert_eq!(unescape(r"Caf\xc3\xa9 1\x5c2\x"), r"Café 1\2\x");
    }
    #[test]
    fn previous_network_stays_as_fallback() {
        let mut c = Config::default();
        c.wifi = Wifi { ssid: "new".into(), password: "12345678".into() };
        assert_eq!(wpa_conf(&c).matches("network=").count(), 1);
        c.wifi_previous = Wifi { ssid: "old".into(), password: "12345678".into() };
        assert_eq!(wpa_conf(&c).matches("network=").count(), 2);
    }
}
