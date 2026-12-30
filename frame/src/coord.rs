//! Makes sure no two frames show the same photo at the same time.
//!
//! There is no server. A frame that wants to show a photo *claims* it, and every
//! frame it can currently reach has to acknowledge the claim before it is shown.
//!
//! If a known frame does not answer, neither side can tell what the other is doing.
//! Both then fall back to a rule that needs no communication: every photo has one
//! "owner" among all known frames (highest hash of photo+frame), and a photo owned by
//! an unreachable frame is off limits. The unreachable frame applies the same rule, so
//! the two sides draw from sets that cannot overlap.
//!
//! This file is pure logic: no sockets, no clock of its own, so it can be unit-tested.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

pub type Pid = String;

/// A peer is considered unreachable after this long without a packet.
pub const SILENCE: Duration = Duration::from_secs(10);
/// How long to wait for every reachable peer to acknowledge a claim.
pub const ACK_TIMEOUT: Duration = Duration::from_millis(2000);
/// Known frames that stay away this long (of our uptime) are forgotten.
const FORGET_AFTER_SECS: u64 = 12 * 3600;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t")]
pub enum Msg {
    /// "This is what I am showing and what I want to show next."
    #[serde(rename = "state")]
    State {
        id: String,
        name: String,
        /// Everything visible right now (two entries during a cross-fade).
        shown: Vec<Pid>,
        next: Option<Pid>,
        seq: u64,
        /// The sender is listening for the first time and wants everyone's state.
        hello: bool,
    },
    #[serde(rename = "ack")]
    Ack { id: String, to: String, seq: u64, ok: bool },
}

struct Peer {
    name: String,
    last: Instant,
    silent: bool,
    shown: Vec<Pid>,
    next: Option<Pid>,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct Known {
    #[serde(default)]
    pub ip: String,
    #[serde(default)]
    pub absent_secs: u64,
}

struct Claim {
    pid: Pid,
    seq: u64,
    since: Instant,
    waiting: HashSet<String>,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum ClaimStatus {
    None,
    Pending,
    Granted,
    Lost,
}

pub struct Coord {
    me: String,
    pub name: String,
    peers: HashMap<String, Peer>,
    pub roster: BTreeMap<String, Known>,
    shown: Vec<Pid>,
    claim: Option<Claim>,
    lost: bool,
    seq: u64,
    /// Set when another frame turns out to show our photo and we are the one to move.
    must_move: bool,
}

fn weight(pid: &str, frame: &str) -> [u8; 32] {
    Sha256::new().chain_update(pid).chain_update([0]).chain_update(frame).finalize().into()
}

impl Coord {
    pub fn new(me: String, name: String, roster: BTreeMap<String, Known>) -> Self {
        let mut roster = roster;
        roster.remove(&me);
        Coord {
            me, name, roster,
            peers: HashMap::new(),
            shown: vec![],
            claim: None,
            lost: false,
            seq: 0,
            must_move: false,
        }
    }

    fn reachable(&self, id: &str, now: Instant) -> bool {
        self.peers.get(id).is_some_and(|p| !p.silent && now - p.last < SILENCE)
    }

    pub fn reachable_peers(&self, now: Instant) -> Vec<String> {
        let mut v: Vec<_> = self.peers.iter().filter(|(id, _)| self.reachable(id, now))
            .map(|(_, p)| p.name.clone()).collect();
        v.sort();
        v
    }

    fn owner(&self, pid: &str) -> &str {
        self.roster.keys().chain(std::iter::once(&self.me))
            .max_by_key(|id| weight(pid, id)).unwrap()
    }

    /// Lower weight wins when two frames want the same photo in the same instant.
    fn i_win(&self, pid: &str, other: &str) -> bool {
        weight(pid, &self.me) < weight(pid, other)
    }

    /// Is some other frame showing or about to show this photo, as far as we know?
    /// The last known photo of a silent frame stays reserved: it may be stuck on it.
    fn in_use_by_peer(&self, pid: &str) -> bool {
        self.peers.values().any(|p| p.shown.iter().any(|s| s == pid) || p.next.as_deref() == Some(pid))
    }

    fn owner_ok(&self, pid: &str, now: Instant) -> bool {
        let o = self.owner(pid);
        o == self.me || self.reachable(o, now)
    }

    pub fn allowed(&self, pid: &str, now: Instant) -> bool {
        !self.in_use_by_peer(pid) && self.owner_ok(pid, now)
    }

    /// Pick a photo at random. `recent` is avoided when there is anything else.
    pub fn pick(&self, library: &[Pid], recent: &HashSet<Pid>, now: Instant,
                random_below: impl Fn(usize) -> usize) -> Option<Pid> {
        let free: Vec<&Pid> = library.iter()
            .filter(|p| !self.shown.contains(p) && !self.in_use_by_peer(p)).collect();
        let owned: Vec<&Pid> = free.iter().copied().filter(|p| self.owner_ok(p, now)).collect();
        // With an empty screen and nothing we may safely show, a photo beats a blank panel.
        let pool = if owned.is_empty() && self.shown.is_empty() { free } else { owned };
        let fresh: Vec<&Pid> = pool.iter().copied().filter(|p| !recent.contains(*p)).collect();
        let pool = if fresh.is_empty() { pool } else { fresh };
        (!pool.is_empty()).then(|| pool[random_below(pool.len())].clone())
    }

    pub fn claim(&mut self, pid: Pid, now: Instant) {
        self.seq += 1;
        let waiting = self.peers.keys().filter(|id| self.reachable(id, now)).cloned().collect();
        self.lost = false;
        self.claim = Some(Claim { pid, seq: self.seq, since: now, waiting });
    }

    pub fn drop_claim(&mut self) {
        self.claim = None;
        self.lost = false;
        self.seq += 1;
    }

    pub fn claim_status(&mut self, now: Instant) -> ClaimStatus {
        if self.lost {
            return ClaimStatus::Lost;
        }
        let Some(c) = &self.claim else { return ClaimStatus::None };
        if c.waiting.is_empty() {
            return ClaimStatus::Granted;
        }
        if now - c.since < ACK_TIMEOUT {
            return ClaimStatus::Pending;
        }
        // Whoever did not answer is unreachable from now on; re-check under that rule.
        let pid = c.pid.clone();
        for id in std::mem::take(&mut self.claim.as_mut().unwrap().waiting) {
            if let Some(p) = self.peers.get_mut(&id) {
                p.silent = true;
            }
        }
        if self.shown.is_empty() || self.allowed(&pid, now) {
            ClaimStatus::Granted
        } else {
            self.claim = None;
            self.lost = true;
            ClaimStatus::Lost
        }
    }

    /// The granted claim starts to appear; the old photo is visible until `settled`.
    pub fn start_showing(&mut self) {
        if let Some(c) = self.claim.take() {
            self.shown.push(c.pid);
        }
        self.seq += 1;
        self.must_move = false;
    }

    /// The cross-fade finished: only the newest photo is still visible.
    pub fn settled(&mut self) {
        let n = self.shown.len();
        if n > 1 {
            self.shown.drain(..n - 1);
        }
        self.seq += 1;
    }

    pub fn must_move(&self) -> bool {
        self.must_move
    }

    pub fn state(&self, hello: bool) -> Msg {
        Msg::State {
            id: self.me.clone(),
            name: self.name.clone(),
            shown: self.shown.clone(),
            next: self.claim.as_ref().map(|c| c.pid.clone()),
            seq: self.seq,
            hello,
        }
    }

    /// Handle a packet. Returns the reply for the sender, if any.
    pub fn on_msg(&mut self, msg: Msg, ip: &str, now: Instant) -> Option<Msg> {
        match msg {
            Msg::State { id, name, shown, next, seq, hello } => {
                if id == self.me {
                    return None;
                }
                let k = self.roster.entry(id.clone()).or_default();
                k.ip = ip.to_string();
                k.absent_secs = 0;

                // Both already on screen (e.g. two groups of frames just found each other).
                if let Some(cur) = self.shown.last().cloned() {
                    if shown.contains(&cur) && !self.i_win(&cur, &id) {
                        self.must_move = true;
                    }
                }
                let mut ok = true;
                if let Some(theirs) = &next {
                    if self.shown.contains(theirs) {
                        ok = false;
                    }
                }
                if let Some(mine) = self.claim.as_ref().map(|c| c.pid.clone()) {
                    if shown.contains(&mine) {
                        self.claim = None;
                        self.lost = true;
                    } else if next.as_ref() == Some(&mine) {
                        if self.i_win(&mine, &id) {
                            ok = false;
                        } else {
                            self.claim = None;
                            self.lost = true;
                        }
                    }
                }
                let claims = next.is_some();
                self.peers.insert(id.clone(), Peer {
                    name, last: now, silent: false, shown,
                    // A claim we refused will not be shown.
                    next: if ok { next } else { None },
                });
                if claims {
                    Some(Msg::Ack { id: self.me.clone(), to: id, seq, ok })
                } else if hello {
                    Some(self.state(false))
                } else {
                    None
                }
            }
            Msg::Ack { id, to, seq, ok } => {
                if to != self.me {
                    return None;
                }
                if let Some(p) = self.peers.get_mut(&id) {
                    p.last = now;
                    p.silent = false;
                }
                if let Some(c) = self.claim.as_mut().filter(|c| c.seq == seq) {
                    if ok {
                        c.waiting.remove(&id);
                    } else {
                        self.claim = None;
                        self.lost = true;
                    }
                }
                None
            }
        }
    }

    /// Call about once a minute. Returns true when the roster changed enough to save.
    pub fn age_roster(&mut self, secs: u64, now: Instant) -> bool {
        let away: Vec<String> =
            self.roster.keys().filter(|id| !self.reachable(id, now)).cloned().collect();
        for id in &away {
            self.roster.get_mut(id).unwrap().absent_secs += secs;
        }
        let before = self.roster.len();
        self.roster.retain(|_, k| k.absent_secs < FORGET_AFTER_SECS);
        self.peers.retain(|id, _| self.roster.contains_key(id));
        !away.is_empty() || before != self.roster.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lib(n: usize) -> Vec<Pid> {
        (0..n).map(|i| format!("p{i}")).collect()
    }
    fn coord(id: &str, all: &[&str]) -> Coord {
        let r = all.iter().map(|s| (s.to_string(), Known::default())).collect();
        Coord::new(id.into(), id.into(), r)
    }
    fn deliver(from: &mut Coord, to: &mut Coord, now: Instant) {
        if let Some(reply) = to.on_msg(from.state(false), "ip", now) {
            from.on_msg(reply, "ip", now);
        }
    }

    #[test]
    fn simultaneous_claims_have_exactly_one_winner() {
        let t = Instant::now();
        for i in 0..200 {
            let (mut a, mut b) = (coord("a", &["b"]), coord("b", &["a"]));
            deliver(&mut a, &mut b, t);
            deliver(&mut b, &mut a, t);
            let p = format!("p{i}");
            a.claim(p.clone(), t);
            b.claim(p, t);
            // Packets cross in flight.
            let (ma, mb) = (a.state(false), b.state(false));
            let (ra, rb) = (b.on_msg(ma, "ip", t), a.on_msg(mb, "ip", t));
            if let Some(m) = ra { a.on_msg(m, "ip", t); }
            if let Some(m) = rb { b.on_msg(m, "ip", t); }
            let s = [a.claim_status(t), b.claim_status(t)];
            assert!(s.contains(&ClaimStatus::Granted) && s.contains(&ClaimStatus::Lost), "{s:?}");
        }
    }

    #[test]
    fn isolated_frames_draw_from_disjoint_sets() {
        let t = Instant::now();
        let ids = ["a", "b", "c", "d"];
        let cs: Vec<Coord> = ids.iter().map(|i| coord(i, &ids)).collect();
        for p in lib(500) {
            assert_eq!(cs.iter().filter(|c| c.allowed(&p, t)).count(), 1);
        }
    }

    #[test]
    fn claim_is_refused_for_a_photo_on_screen() {
        let t = Instant::now();
        let (mut a, mut b) = (coord("a", &["b"]), coord("b", &["a"]));
        deliver(&mut b, &mut a, t);
        deliver(&mut a, &mut b, t);
        a.claim("x".into(), t);
        deliver(&mut a, &mut b, t);
        assert_eq!(a.claim_status(t), ClaimStatus::Granted);
        a.start_showing();
        // b never hears that a shows x, but knows a claimed it.
        assert!(!b.allowed("x", t));
        b.claim("x".into(), t);
        deliver(&mut b, &mut a, t);
        assert_eq!(b.claim_status(t), ClaimStatus::Lost);
    }

    #[test]
    fn silent_peer_forces_the_owner_rule() {
        let t = Instant::now();
        let (mut a, mut b) = (coord("a", &["b"]), coord("b", &["a"]));
        deliver(&mut b, &mut a, t);
        deliver(&mut a, &mut b, t);
        for p in lib(50) {
            a.claim(p.clone(), t);
            a.shown = vec!["zz".into()];
            let later = t + ACK_TIMEOUT;
            let want = if a.owner(&p) == "a" { ClaimStatus::Granted } else { ClaimStatus::Lost };
            assert_eq!(a.claim_status(later), want);
            a.drop_claim();
            a.peers.get_mut("b").unwrap().silent = false;
        }
    }

    #[test]
    fn a_vanished_peer_keeps_its_photo_until_it_is_forgotten() {
        let t = Instant::now();
        let mut a = coord("a", &["b"]);
        let mine = lib(100).into_iter().find(|p| a.owner(p) == "a").unwrap();
        a.on_msg(Msg::State { id: "b".into(), name: "b".into(), shown: vec![mine.clone()],
            next: None, seq: 1, hello: false }, "ip", t);
        let later = t + Duration::from_secs(3600);
        assert!(!a.allowed(&mine, later));
        a.age_roster(FORGET_AFTER_SECS, later);
        assert!(a.allowed(&mine, later));
    }
}
