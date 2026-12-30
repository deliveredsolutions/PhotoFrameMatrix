//! Mounts the NAS share with the kernel's SMB client (read-only).
use std::ffi::CString;
use std::io;
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub struct Unc {
    pub host: String,
    pub share: String,
    pub sub: String,
}

pub fn parse_unc(p: &str) -> Option<Unc> {
    let p = p.trim().replace('/', "\\");
    let mut it = p.strip_prefix(r"\\")?.split('\\').filter(|s| !s.is_empty());
    let (host, share) = (it.next()?.to_string(), it.next()?.to_string());
    let sub: Vec<&str> = it.collect();
    if sub.contains(&"..") {
        return None;
    }
    Some(Unc { host, share, sub: sub.join("/") })
}

/// Quick check that the NAS is powered on before asking the kernel to mount it.
pub fn probe(host: &str) -> Result<IpAddr, String> {
    let addrs: Vec<SocketAddr> = (host, 445).to_socket_addrs()
        .map_err(|e| format!("cannot resolve {host}: {e}"))?.collect();
    for a in &addrs {
        if TcpStream::connect_timeout(a, Duration::from_secs(4)).is_ok() {
            return Ok(a.ip());
        }
    }
    Err(format!("NAS {host} is offline"))
}

fn options(ip: IpAddr, user: &str, pass: &str) -> String {
    // The kernel splits options at commas; a doubled comma is a literal one.
    let esc = |s: &str| s.replace(',', ",,");
    let (domain, user) = match user.split_once('\\') {
        Some((d, u)) => (Some(d), u),
        None => (None, user),
    };
    let mut o = format!("ip={ip},");
    if let Some(d) = domain {
        o += &format!("domain={},", esc(d));
    }
    o += &format!("user={},", esc(user));
    // soft + short echo: a NAS that is switched off mid-copy gives an error, not a hang.
    o += "soft,echo_interval=5,iocharset=utf8,noserverino,actimeo=1,";
    o += &format!("pass={}", esc(pass));
    o
}

/// The folder has to be part of the device name; the kernel silently ignores the old
/// "prefixpath" option and would expose the whole share.
fn source(u: &Unc) -> String {
    let mut s = format!("//{}/{}", u.host, u.share);
    if !u.sub.is_empty() {
        s += &format!("/{}", u.sub);
    }
    s
}

pub fn mount(u: &Unc, ip: IpAddr, user: &str, pass: &str, at: &Path) -> Result<(), String> {
    std::fs::create_dir_all(at).map_err(|e| e.to_string())?;
    let c = |s: &str| CString::new(s).map_err(|_| "NUL character in NAS settings".to_string());
    let src = c(&source(u))?;
    let dst = c(&at.to_string_lossy())?;
    let fs = c("cifs")?;
    let data = c(&options(ip, user, pass))?;
    let flags = libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    let r = unsafe {
        libc::mount(src.as_ptr(), dst.as_ptr(), fs.as_ptr(), flags, data.as_ptr().cast())
    };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    Err(match e.raw_os_error() {
        Some(libc::EACCES) | Some(libc::EPERM) | Some(libc::EKEYREJECTED) =>
            "NAS refused the username or password".into(),
        Some(libc::ENOENT) | Some(libc::ENXIO) => "the share or folder does not exist on the NAS".into(),
        _ => format!("cannot open the NAS share: {e}"),
    })
}

pub fn unmount(at: &Path) {
    if let Ok(p) = CString::new(at.to_string_lossy().as_bytes()) {
        unsafe { libc::umount2(p.as_ptr(), libc::MNT_DETACH) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unc_paths() {
        let u = parse_unc(r"\\10.10.1.254\photoframe\landscape").unwrap();
        assert_eq!((u.host.as_str(), u.share.as_str(), u.sub.as_str()),
                   ("10.10.1.254", "photoframe", "landscape"));
        assert_eq!(source(&u), "//10.10.1.254/photoframe/landscape");
        assert_eq!(parse_unc("//nas/a/b c/d").unwrap().sub, "b c/d");
        for bad in ["", r"\\nas", r"nas\x", r"\\nas\x\..\y"] {
            assert!(parse_unc(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn commas_in_passwords_are_escaped() {
        let o = options("1.2.3.4".parse().unwrap(), r"DOM\bob", "a,b");
        assert!(o.ends_with("pass=a,,b") && o.contains("domain=DOM,user=bob,"));
    }
}
