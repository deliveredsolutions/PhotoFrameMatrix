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
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

pub const PORT: u16 = 47810;
const MAX_RECORD: usize = 1 << 20;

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
}

/// What arrives: a JSON command, or a piece of an update file.
pub enum Rec {
    Json(Value),
    Data(Vec<u8>),
}

impl Conn {
    fn accept(mut s: TcpStream, key: &[u8; 32]) -> io::Result<Self> {
        s.set_read_timeout(Some(Duration::from_secs(60)))?;
        s.set_write_timeout(Some(Duration::from_secs(30)))?;
        s.set_nodelay(true)?;
        let sn: [u8; 16] = util::random_bytes();
        s.write_all(b"PFM1")?;
        s.write_all(&sn)?;
        let mut cn = [0; 16];
        s.read_exact(&mut cn)?;
        Ok(Conn { rx: Half::new(key, b"c2s", &sn, &cn), tx: Half::new(key, b"s2c", &sn, &cn), s })
    }

    pub fn recv(&mut self) -> io::Result<Rec> {
        let mut l = [0; 4];
        self.s.read_exact(&mut l)?;
        let n = u32::from_be_bytes(l) as usize;
        if n > MAX_RECORD {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "record too large"));
        }
        let mut b = vec![0; n];
        self.s.read_exact(&mut b)?;
        let mut p = self.rx.open(&b)?;
        match p.first() {
            Some(0) => Ok(Rec::Json(serde_json::from_slice(&p[1..])?)),
            Some(1) => Ok(Rec::Data(p.split_off(1))),
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unknown record")),
        }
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
    static OPEN: AtomicUsize = AtomicUsize::new(0);
    let shared = std::sync::Arc::new((key, handle));
    for s in l.incoming().flatten() {
        if OPEN.load(Ordering::SeqCst) >= 8 {
            continue;
        }
        OPEN.fetch_add(1, Ordering::SeqCst);
        let sh = shared.clone();
        std::thread::spawn(move || {
            let r = Conn::accept(s, &sh.0()).and_then(|mut c| (sh.1)(&mut c));
            if let Err(e) = r {
                if e.kind() == io::ErrorKind::PermissionDenied {
                    crate::log!("management: {e}");
                    std::thread::sleep(Duration::from_secs(1)); // slows down guessing
                }
            }
            OPEN.fetch_sub(1, Ordering::SeqCst);
        });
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
