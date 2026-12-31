//! The connection used by the Windows manager app.
//!
//! Both sides know a key derived from the fleet password. Each connection mixes it with
//! fresh random numbers from both ends, then every record is encrypted (AES-256-CBC) and
//! authenticated (HMAC-SHA256 over a counter, IV and ciphertext). Without the password
//! nobody on the network can read the Wi-Fi/NAS credentials, change settings or install
//! an update, and recorded traffic cannot be replayed.
use crate::util;
use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use hmac::{Hmac, Mac};
use serde_json::Value;
use sha2::Sha256;
use std::io::{self, Read, Write};
use std::net::{IpAddr, Shutdown, TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::Duration;

pub const PORT: u16 = 47810;
const MAX_RECORD: usize = 1 << 20;
/// The first record, which shows that the other side knows the password, is always a short command.
const MAX_FIRST: usize = 64 << 10;

/// Open connections that have not shown yet that they know the password, oldest first. Anybody on the network can open
/// one, so they must not be able to keep the apps out: when there are too many, the oldest has to go.
static STRANGERS: Mutex<Vec<(u64, IpAddr, TcpStream)>> = Mutex::new(Vec::new());
const STRANGERS_MAX: usize = 24;
const STRANGERS_PER_ADDRESS: usize = 4;
/// Connections that know the password.
static KNOWN: Mutex<usize> = Mutex::new(0);
const KNOWN_MAX: usize = 8;

fn arrive(id: u64, from: IpAddr, s: &TcpStream) -> io::Result<()> {
    let mut l = STRANGERS.lock().unwrap();
    let same = l.iter().filter(|x| x.1 == from).count();
    let out = if same >= STRANGERS_PER_ADDRESS { l.iter().position(|x| x.1 == from) } else if l.len() >= STRANGERS_MAX { Some(0) } else { None };
    if let Some(i) = out {
        let _ = l.remove(i).2.shutdown(Shutdown::Both); // its thread notices and ends
    }
    l.push((id, from, s.try_clone()?));
    Ok(())
}
fn forget(id: u64) -> bool {
    let mut l = STRANGERS.lock().unwrap();
    let n = l.len();
    l.retain(|x| x.0 != id);
    l.len() < n
}

pub fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("any key length");
    for p in parts {
        m.update(p);
    }
    m.finalize().into_bytes().into()
}

/// Compare without leaking the position of the first difference.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |x, (a, b)| x | (a ^ b)) == 0
}

struct Half {
    enc: [u8; 32],
    mac: [u8; 32],
    seq: u64,
}

impl Half {
    fn new(key: &[u8; 32], label: &[u8], sn: &[u8], cn: &[u8]) -> Self {
        Half { enc: hmac(key, &[label, b" enc", sn, cn]), mac: hmac(key, &[label, b" mac", sn, cn]), seq: 0 }
    }
    fn seal(&mut self, plain: &[u8]) -> Vec<u8> {
        let iv: [u8; 16] = util::random_bytes();
        let ct = cbc::Encryptor::<aes::Aes256>::new(&self.enc.into(), &iv.into()).encrypt_padded_vec_mut::<Pkcs7>(plain);
        let tag = hmac(&self.mac, &[&self.seq.to_be_bytes(), &iv, &ct]);
        self.seq += 1;
        let mut v = ((16 + ct.len() + 32) as u32).to_be_bytes().to_vec();
        v.extend(iv);
        v.extend(ct);
        v.extend(tag);
        v
    }
    fn open(&mut self, rec: &[u8]) -> io::Result<Vec<u8>> {
        let bad = || io::Error::new(io::ErrorKind::PermissionDenied, "wrong fleet password or damaged data");
        if rec.len() < 16 + 16 + 32 {
            return Err(bad());
        }
        let (body, tag) = rec.split_at(rec.len() - 32);
        if !same(&hmac(&self.mac, &[&self.seq.to_be_bytes(), body]), tag) {
            return Err(bad());
        }
        self.seq += 1;
        let iv: [u8; 16] = body[..16].try_into().unwrap();
        cbc::Decryptor::<aes::Aes256>::new(&self.enc.into(), &iv.into())
            .decrypt_padded_vec_mut::<Pkcs7>(&body[16..]).map_err(|_| bad())
    }
}

pub struct Conn {
    s: TcpStream,
    rx: Half,
    tx: Half,
    id: u64,
    known: bool,
}

impl Drop for Conn {
    fn drop(&mut self) {
        if self.known {
            *KNOWN.lock().unwrap() -= 1;
        }
    }
}

/// What arrives: a JSON command, or a piece of an update file.
pub enum Rec {
    Json(Value),
    Data(Vec<u8>),
}

impl Conn {
    fn accept(mut s: TcpStream, key: &[u8; 32], id: u64) -> io::Result<Self> {
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        s.set_write_timeout(Some(Duration::from_secs(30)))?;
        s.set_nodelay(true)?;
        let sn: [u8; 16] = util::random_bytes();
        s.write_all(b"PFM1")?;
        s.write_all(&sn)?;
        let mut cn = [0; 16];
        s.read_exact(&mut cn)?;
        Ok(Conn { rx: Half::new(key, b"c2s", &sn, &cn), tx: Half::new(key, b"s2c", &sn, &cn), s, id, known: false })
    }

    pub fn recv(&mut self) -> io::Result<Rec> {
        let mut l = [0; 4];
        self.s.read_exact(&mut l)?;
        let n = u32::from_be_bytes(l) as usize;
        if n > if self.known { MAX_RECORD } else { MAX_FIRST } {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "record too large"));
        }
        let mut b = vec![0; n];
        self.s.read_exact(&mut b)?;
        let mut p = self.rx.open(&b)?;
        if !self.known {
            self.welcome()?;
        }
        match p.first() {
            Some(0) => Ok(Rec::Json(serde_json::from_slice(&p[1..])?)),
            Some(1) => Ok(Rec::Data(p.split_off(1))),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unknown record")),
        }
    }

    /// The first record was right: this is one of the apps.
    fn welcome(&mut self) -> io::Result<()> {
        if !forget(self.id) {
            return Err(io::ErrorKind::ConnectionAborted.into()); // was just sent away to make room
        }
        let mut k = KNOWN.lock().unwrap();
        if *k >= KNOWN_MAX {
            return Err(io::Error::other("too many connections"));
        }
        *k += 1;
        self.known = true;
        self.s.set_read_timeout(Some(Duration::from_secs(60)))
    }

    pub fn send(&mut self, v: &Value) -> io::Result<()> {
        let mut p = vec![0u8];
        p.extend(v.to_string().bytes());
        let r = self.tx.seal(&p);
        self.s.write_all(&r)
    }
}

pub fn serve(key: impl Fn() -> [u8; 32] + Send + Sync + 'static,
             handle: impl Fn(&mut Conn) -> io::Result<()> + Send + Sync + 'static) {
    let l = loop {
        match TcpListener::bind(("0.0.0.0", PORT)) {
            Ok(l) => break l,
            Err(e) => {
                crate::log!("management port: {e}");
                std::thread::sleep(Duration::from_secs(5));
            }
        }
    };
    let shared = std::sync::Arc::new((key, handle));
    let mut id = 0;
    for s in l.incoming() {
        let Ok(s) = s else {
            std::thread::sleep(Duration::from_millis(100)); // for example too many open files
            continue;
        };
        id += 1;
        let Ok(from) = s.peer_addr() else { continue };
        if arrive(id, from.ip(), &s).is_err() {
            continue;
        }
        let sh = shared.clone();
        let t = std::thread::Builder::new().spawn(move || {
            let r = Conn::accept(s, &sh.0(), id).and_then(|mut c| (sh.1)(&mut c));
            forget(id);
            if let Err(e) = r {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    // Not every time, or a stranger could push everything else out of the log.
                    static LAST: Mutex<f64> = Mutex::new(-1e9);
                    let (mut last, now) = (LAST.lock().unwrap(), util::uptime());
                    if now - *last > 30.0 {
                        *last = now;
                        crate::log!("management: {} from {}", e, from.ip());
                    }
                }
            }
        });
        if t.is_err() {
            forget(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_reject_tampering_replay_and_wrong_keys() {
        let k = [7; 32];
        let mut a = Half::new(&k, b"x", b"s", b"c");
        let r1 = a.seal(b"hello");
        let mut b = Half::new(&k, b"x", b"s", b"c");
        assert_eq!(b.open(&r1[4..]).unwrap(), b"hello");
        assert!(b.open(&r1[4..]).is_err(), "replay");
        let mut r2 = a.seal(b"world");
        r2[22] ^= 1;
        assert!(b.open(&r2[4..]).is_err(), "tampered");
        assert!(Half::new(&[8; 32], b"x", b"s", b"c").open(&r1[4..]).is_err(), "wrong key");
    }
}
