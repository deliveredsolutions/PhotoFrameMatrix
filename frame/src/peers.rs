//! Carries the messages of coord.rs between the frames, and answers the manager's search.
use crate::{coord::Msg, mgmt, net};
use serde_json::Value;
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};

pub const PORT: u16 = 47800;
const MAGIC: &[u8; 4] = b"PFP1";

pub enum Incoming {
    Peer(Msg, SocketAddr),
    /// The manager is looking for frames.
    Probe(SocketAddr),
}

pub struct Net {
    sock: UdpSocket,
    loss: Option<String>,
}

impl Net {
    pub fn open() -> std::io::Result<Self> {
        let sock = UdpSocket::bind(("0.0.0.0", PORT))?;
        sock.set_broadcast(true)?;
        Ok(Net { sock, loss: std::env::var("PF_TEST_LOSS").ok() })
    }

    fn pack(key: &[u8; 32], m: &Msg) -> Vec<u8> {
        let j = serde_json::to_vec(m).unwrap();
        let mut v = MAGIC.to_vec();
        v.extend(&mgmt::hmac(key, &[b"peer", &j])[..16]);
        v.extend(j);
        v
    }

    /// Broadcasts are not repeated by Wi-Fi when lost, so known frames also get a copy each.
    pub fn send_all(&self, key: &[u8; 32], m: &Msg, known: &[String]) {
        let p = Self::pack(key, m);
        for i in net::interfaces() {
            let _ = self.sock.send_to(&p, (i.broadcast, PORT));
        }
        for ip in known.iter().filter_map(|s| s.parse::<Ipv4Addr>().ok()) {
            let _ = self.sock.send_to(&p, (ip, PORT));
        }
    }

    pub fn send_to(&self, key: &[u8; 32], m: &Msg, to: SocketAddr) {
        let _ = self.sock.send_to(&Self::pack(key, m), to);
    }

    pub fn answer_probe(&self, v: &Value, to: SocketAddr) {
        let _ = self.sock.send_to(v.to_string().as_bytes(), to);
    }

    /// Test hook: a file holding the percentage of packets to lose.
    fn lossy(&self) -> bool {
        let Some(f) = &self.loss else { return false };
        std::fs::read_to_string(f).ok().and_then(|s| s.trim().parse::<usize>().ok())
            .is_some_and(|p| crate::util::random_below(100) < p)
    }

    pub fn recv(&self, key: impl Fn() -> [u8; 32]) -> Option<Incoming> {
        let mut b = [0u8; 4096];
        let Ok((n, from)) = self.sock.recv_from(&mut b) else {
            std::thread::sleep(std::time::Duration::from_millis(200));
            return None;
        };
        if self.lossy() {
            return None;
        }
        let b = &b[..n];
        if n > 20 && &b[..4] == MAGIC {
            if !mgmt::same(&mgmt::hmac(&key(), &[b"peer", &b[20..]])[..16], &b[4..20]) {
                return None; // another fleet, or somebody guessing
            }
            return serde_json::from_slice(&b[20..]).ok().map(|m| Incoming::Peer(m, from));
        }
        let v: Value = serde_json::from_slice(b).ok()?;
        (v["t"] == "probe").then_some(Incoming::Probe(from))
    }
}
