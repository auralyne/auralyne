//! The owner proof between a launcher-started brain and this client, the
//! same handshake as the Mac app (`BrainLaunch.ownerProof`) and the brain
//! (`server/__init__.py`): whoever starts the brain gives it a fresh random
//! token in `FREEFALL_OWNER_TOKEN`. The client sends a fresh nonce and
//! HMAC-SHA256(token, "freefall owner app\n" + nonce) in `session.create`;
//! the brain answers HMAC-SHA256(token, "freefall owner brain\n" + nonce) in
//! `session.created`. The token itself never crosses the socket, and a
//! program that only holds the port cannot answer.

/// The variable the brain reads its token from (and the launcher sets).
pub const TOKEN_ENV: &str = "FREEFALL_OWNER_TOKEN";
/// The brain URL the launcher started that brain on: the token only proves
/// a brain at this address.
pub const BRAIN_ENV: &str = "FREEFALL_OWNER_BRAIN";

use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant};

use tungstenite::Message;
use tungstenite::protocol::frame::coding::CloseCode;

#[derive(Clone, Copy)]
pub enum Role {
    App,
    Brain,
}

impl Role {
    fn label(self) -> &'static [u8] {
        match self {
            Role::App => b"freefall owner app\n",
            Role::Brain => b"freefall owner brain\n",
        }
    }
}

/// 32 random bytes as 64 hex digits: a token or a nonce.
pub fn random_hex() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| format!("no random bytes for the brain's owner token: {e}"))?;
    Ok(hex(&bytes))
}

/// HMAC-SHA256(token, role + nonce) as lowercase hex.
pub fn proof(token: &str, role: Role, nonce: &str) -> String {
    let mut message = role.label().to_vec();
    message.extend_from_slice(nonce.as_bytes());
    hex(&hmac_sha256(token.as_bytes(), &message))
}

/// Whether two proofs are equal, in time that does not depend on where
/// they differ.
pub fn matches(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The token the launcher gave this client for `brain`, from the
/// environment. None when it started no brain, or started it elsewhere.
pub fn from_env(brain: &str) -> Option<String> {
    let token = std::env::var(TOKEN_ENV).ok().filter(|t| t.len() >= 32)?;
    let url = std::env::var(BRAIN_ENV).ok()?;
    (url == brain).then_some(token)
}

/// What listens at a brain address.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Listener {
    Nothing,
    /// A Freefall brain: it upgrades `/v1/freefall-probe` and closes it with
    /// 1008 before any session exists (`server/__init__.py` `websocket`).
    /// No session, key or frame is involved.
    Freefall,
    /// Any other program (another app holding the port).
    Other,
}

/// Probe `addr`: the connect within `timeout`, then the handshake and the
/// close within `timeout` more, however much the program there sends.
pub fn listener(addr: SocketAddr, timeout: Duration) -> Listener {
    let Ok(stream) = TcpStream::connect_timeout(&addr, timeout) else {
        return Listener::Nothing;
    };
    let deadline = Instant::now() + timeout;
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));
    let url = format!("ws://{addr}/v1/freefall-probe");
    let Ok((mut ws, _)) = tungstenite::client::client(url.as_str(), stream) else {
        return Listener::Other;
    };
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() || ws.get_ref().set_read_timeout(Some(left)).is_err() {
            return Listener::Other;
        }
        match ws.read() {
            Ok(Message::Close(Some(frame))) if frame.code == CloseCode::Policy => return Listener::Freefall,
            Ok(Message::Close(_)) | Err(_) => return Listener::Other,
            Ok(_) => {}
        }
    }
}

/// Where this launch's brain goes, for the address the client was given.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// Start our brain here. `moved`: the asked port was held by another
    /// program, and this note says so.
    Start { addr: SocketAddr, moved: Option<String> },
    /// A Freefall brain someone else runs answers at the asked address: use
    /// it, unverified.
    Use(SocketAddr),
}

/// The ports tried after the asked one, as the Mac app (8766 to 8775 for 8765).
pub const MORE_PORTS: u16 = 10;

/// Pick the place for `asked` with `probe` (`listener` outside tests).
pub fn place(asked: SocketAddr, probe: &dyn Fn(SocketAddr) -> Listener) -> Result<Place, String> {
    match probe(asked) {
        Listener::Nothing => {
            return Ok(Place::Start {
                addr: asked,
                moved: None,
            });
        }
        Listener::Freefall => return Ok(Place::Use(asked)),
        Listener::Other => {}
    }
    let last = asked.port().saturating_add(MORE_PORTS);
    for port in asked.port().saturating_add(1)..=last {
        let addr = SocketAddr::new(asked.ip(), port);
        if probe(addr) == Listener::Nothing {
            let moved = format!(
                "Port {} is used by another program (not a Freefall brain), so Freefall's brain listens on {port} this time.",
                asked.port()
            );
            return Ok(Place::Start {
                addr,
                moved: Some(moved),
            });
        }
    }
    let p = asked.port();
    let which = if cfg!(windows) {
        format!("netstat -ano | findstr :{p}")
    } else {
        format!("ss -ltnp | grep :{p}")
    };
    Err(format!(
        "Port {p} is used by another program (not a Freefall brain), and so are ports {} to {last}. \
         Close the program using port {p} (see which one with: {which}), then start Freefall again.",
        p.saturating_add(1)
    ))
}

/// The brain URL for `addr`.
pub fn url(addr: SocketAddr) -> String {
    format!("ws://{addr}{}", crate::protocol::SESSION_PATH)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..32].copy_from_slice(&sha256(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner: Vec<u8> = block.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(message);
    let mut outer: Vec<u8> = block.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&sha256(&inner));
    sha256(&outer)
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in padded.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_hmac_match_the_standard_vectors() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // RFC 4231 test cases 2 and 6 (a key longer than the block).
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        assert_eq!(
            hex(&hmac_sha256(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn proofs_are_the_brains_proofs() {
        // Python: hmac.new(b"t" * 32, b"freefall owner app\n" + b"n" * 32, sha256).hexdigest()
        let token = "t".repeat(32);
        let nonce = "n".repeat(32);
        let app = proof(&token, Role::App, &nonce);
        let brain = proof(&token, Role::Brain, &nonce);
        assert_eq!(app, PY_APP);
        assert_eq!(brain, PY_BRAIN);
        assert!(matches(&app, PY_APP) && !matches(&app, &brain) && !matches(&app, "short"));
    }

    // Computed with the brain's own owner_proof (server/__init__.py).
    const PY_APP: &str = "414478ee5e3b3849c5c20943ae231d5df63f434a806eda17eb925f534425b349";
    const PY_BRAIN: &str = "7347298f512ba4252d77c5c7b308848cf08b82624d70ba197e0e83f342a32351";

    #[test]
    fn random_hex_is_fresh_and_long_enough_for_the_brain() {
        let a = random_hex().unwrap();
        let b = random_hex().unwrap();
        assert_eq!(a.len(), 64);
        assert!(a.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(a, b);
    }

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    #[test]
    fn another_program_on_the_port_moves_our_brain_to_the_next_free_one() {
        let free = |a: SocketAddr| {
            if a.port() == 8765 {
                Listener::Nothing
            } else {
                Listener::Other
            }
        };
        assert_eq!(
            place(addr(8765), &free),
            Ok(Place::Start {
                addr: addr(8765),
                moved: None
            })
        );
        let freefall = |_: SocketAddr| Listener::Freefall;
        assert_eq!(place(addr(8765), &freefall), Ok(Place::Use(addr(8765))));
        // 8765 is another program, 8766 a Freefall brain we cannot prove: skip both.
        let busy = |a: SocketAddr| match a.port() {
            8765 => Listener::Other,
            8766 => Listener::Freefall,
            _ => Listener::Nothing,
        };
        match place(addr(8765), &busy).unwrap() {
            Place::Start {
                addr: a,
                moved: Some(note),
            } => {
                assert_eq!(a, addr(8767));
                assert!(
                    note.contains("Port 8765 is used by another program") && note.contains("8767"),
                    "{note}"
                );
            }
            other => panic!("{other:?}"),
        }
        let full = |_: SocketAddr| Listener::Other;
        let err = place(addr(8765), &full).unwrap_err();
        assert!(err.contains("8766 to 8775"), "{err}");
        assert_eq!(url(addr(8767)), "ws://127.0.0.1:8767/v1/session");
    }

    #[test]
    fn the_probe_tells_a_freefall_brain_from_another_program_and_an_empty_port() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let wait = Duration::from_secs(2);
        let empty = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert_eq!(listener(empty, wait), Listener::Nothing);

        // A program that answers HTTP but is no WebSocket brain.
        let other = TcpListener::bind("127.0.0.1:0").unwrap();
        let other_addr = other.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let (mut s, _) = other.accept().unwrap();
            let mut buf = [0u8; 1024];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n");
        });
        assert_eq!(listener(other_addr, wait), Listener::Other);
        t.join().unwrap();

        // A brain: upgrades the probe, then closes it with 1008.
        let brain = TcpListener::bind("127.0.0.1:0").unwrap();
        let brain_addr = brain.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            let (s, _) = brain.accept().unwrap();
            let mut ws = tungstenite::accept(s).unwrap();
            let frame = tungstenite::protocol::CloseFrame {
                code: CloseCode::Policy,
                reason: "expected /v1/session".into(),
            };
            let _ = ws.close(Some(frame));
            let _ = ws.read();
        });
        assert_eq!(listener(brain_addr, wait), Listener::Freefall);
        t.join().unwrap();
    }
}
