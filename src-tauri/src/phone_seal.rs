//! The encryption between the phone's page and Companion (`phone`); src/lib/phone/seal.ts is
//! the other side. The page comes over plain HTTP, where a browser offers no encryption of its
//! own, so everything after it is encrypted by the page itself. No cipher of our own: HKDF-SHA256
//! (RFC 5869), HMAC-SHA256 and ChaCha20-Poly1305 (RFC 8439), put together as in TLS 1.3 with a
//! key both sides already have. Why, and what it does not solve: docs/decisions.md.
//!
//! The key from the QR code is never sent. A session goes like this:
//! 1. the phone sends 32 random bytes, with a proof that it knows the key;
//! 2. Companion answers with 32 random bytes of its own, which also name the session. From the
//!    key and both random parts each side works out four keys, one per `Use`;
//! 3. the phone opens the stream with a message only that session can make. From then on the
//!    session counts, and it ends with the stream.
//!
//! Every message has a number, which is also the nonce of the cipher: a copy, a message from
//! another session, or one sent back to where it came from does not open.

use ring::aead::{Aad, CHACHA20_POLY1305, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::{hkdf, hmac};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// The random part of one side.
pub const RANDOM: usize = 32;
/// Texts are filled up with spaces to a multiple of this. Otherwise the length would tell
/// which button was pressed.
const BLOCK: usize = 512;
/// Between step 2 and 3 there is only one trip over the network.
const OPEN_WITHIN: Duration = Duration::from_secs(10);
/// Sessions that were not opened (yet); the oldest makes room. Open ones each hold a
/// connection, and `phone` limits those.
const MAX_WAITING: usize = 32;
/// A button pressed longer ago than this does nothing any more: someone may have held it up.
/// The phone knows our clock from the last message, which can be 6 seconds old.
const MAX_AGE_MS: u64 = 20_000;

pub type Id = [u8; RANDOM];

/// What a key is for. The numbering starts at 0 for each of them.
#[derive(Clone, Copy)]
enum Use {
    /// Phone to Mac: start the stream.
    Open,
    /// Phone to Mac: a button.
    Act,
    /// Mac to phone: the result, with the number of that button.
    Answer,
    /// Mac to phone: the stream.
    Events,
}

impl Use {
    fn info(self) -> &'static [u8] {
        match self {
            Use::Open => b"companion phone 1 open",
            Use::Act => b"companion phone 1 act",
            Use::Answer => b"companion phone 1 answer",
            Use::Events => b"companion phone 1 events",
        }
    }
}

/// `None` never happens in practice: the lengths are fixed.
fn derive<L: hkdf::KeyType>(key: &[u8], salt: &[u8], info: &[u8], length: L) -> Option<Vec<u8>> {
    let mut out = vec![0; length.len()];
    let prk = hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(key);
    prk.expand(&[info], length).and_then(|okm| okm.fill(&mut out)).ok()?;
    Some(out)
}

#[derive(Clone)]
pub struct Sealer(LessSafeKey);

impl Sealer {
    fn new(key: &[u8], salt: &[u8], what: Use) -> Option<Self> {
        let bytes = derive(key, salt, what.info(), &CHACHA20_POLY1305)?;
        UnboundKey::new(&CHACHA20_POLY1305, &bytes).ok().map(|k| Sealer(LessSafeKey::new(k)))
    }

    /// Never twice the same number with one key.
    fn nonce(number: u64) -> Nonce {
        let mut nonce = [0; NONCE_LEN];
        nonce[NONCE_LEN - 8..].copy_from_slice(&number.to_be_bytes());
        Nonce::assume_unique_for_key(nonce)
    }

    pub fn seal(&self, number: u64, text: &str) -> Option<Vec<u8>> {
        let mut data = text.as_bytes().to_vec();
        data.resize(data.len().next_multiple_of(BLOCK), b' ');
        self.0.seal_in_place_append_tag(Self::nonce(number), Aad::empty(), &mut data).ok()?;
        Some(data)
    }

    fn open(&self, number: u64, sealed: &[u8]) -> Option<Vec<u8>> {
        let mut data = sealed.to_vec();
        let length = self.0.open_in_place(Self::nonce(number), Aad::empty(), &mut data).ok()?.len();
        data.truncate(length);
        Some(data)
    }
}

struct Session {
    born: Instant,
    /// The phone opened the stream.
    live: bool,
    /// The lowest number the next button may have.
    next: u64,
    open: Sealer,
    act: Sealer,
    answer: Sealer,
    events: Sealer,
}

/// A button that may be pressed.
pub struct Pressed {
    /// What the phone sent: JSON.
    pub text: Vec<u8>,
    pub number: u64,
    pub answer: Sealer,
}

/// The stream of a session.
pub struct Stream {
    pub id: Id,
    pub born: Instant,
    pub events: Sealer,
}

pub struct Sessions {
    key: Vec<u8>,
    hello: hmac::Key,
    all: HashMap<Id, Session>,
}

impl Sessions {
    /// `key`: the bytes from the QR code.
    pub fn new(key: Vec<u8>) -> Option<Self> {
        let hello = derive(&key, &[], b"companion phone 1 hello", hkdf::HKDF_SHA256)?;
        Some(Sessions { hello: hmac::Key::new(hmac::HMAC_SHA256, &hello), key, all: HashMap::new() })
    }

    /// Step 1: the phone's random part and its proof. Someone who copied them gets an answer
    /// too, but cannot do anything with it. `ours` must be new and random.
    pub fn hello(&mut self, body: &[u8], ours: Id, now: Instant) -> Option<()> {
        let (theirs, proof) = body.split_at_checked(RANDOM)?;
        hmac::verify(&self.hello, theirs, proof).ok()?;
        let salt = [theirs, &ours].concat();
        let sealer = |what| Sealer::new(&self.key, &salt, what);
        let session = Session {
            born: now,
            live: false,
            next: 0,
            open: sealer(Use::Open)?,
            act: sealer(Use::Act)?,
            answer: sealer(Use::Answer)?,
            events: sealer(Use::Events)?,
        };
        self.all.retain(|_, s| s.live || now.saturating_duration_since(s.born) < OPEN_WITHIN);
        let waiting = self.all.iter().filter(|(_, s)| !s.live);
        if waiting.clone().count() >= MAX_WAITING
            && let Some(oldest) = waiting.min_by_key(|(_, s)| s.born).map(|(id, _)| *id)
        {
            self.all.remove(&oldest);
        }
        self.all.insert(ours, session);
        Some(())
    }

    /// Step 3: only the phone that asked can make this message, and it works once.
    pub fn open(&mut self, body: &[u8], now: Instant) -> Option<Stream> {
        let (id, sealed) = body.split_first_chunk::<RANDOM>()?;
        let session = self.all.get_mut(id)?;
        if session.live || now.saturating_duration_since(session.born) >= OPEN_WITHIN {
            return None;
        }
        session.open.open(0, sealed)?;
        session.live = true;
        Some(Stream { id: *id, born: session.born, events: session.events.clone() })
    }

    /// A button. The numbers must go up: the phone waits until one has arrived before it sends
    /// the next, so an older one was held up or copied.
    pub fn press(&mut self, body: &[u8], now: Instant) -> Option<Pressed> {
        let (id, rest) = body.split_first_chunk::<RANDOM>()?;
        let (number, sealed) = rest.split_first_chunk::<8>()?;
        let number = u64::from_be_bytes(*number);
        let session = self.all.get_mut(id).filter(|s| s.live && number >= s.next)?;
        let text = session.act.open(number, sealed)?;
        session.next = number.checked_add(1)?;
        let clock = serde_json::from_slice::<Clock>(&text).ok()?.clock;
        let age = clock_at(session.born, now).checked_sub(clock)?;
        (age <= MAX_AGE_MS).then(|| Pressed { text, number, answer: session.answer.clone() })
    }

    /// The stream has ended.
    pub fn close(&mut self, id: &Id) {
        self.all.remove(id);
    }
}

#[derive(serde::Deserialize)]
struct Clock {
    clock: u64,
}

/// The clock of a session, as sent along with every message in the stream.
pub fn clock_at(born: Instant, now: Instant) -> u64 {
    u64::try_from(now.saturating_duration_since(born).as_millis()).unwrap_or(u64::MAX)
}

/// The phone's side, for the tests.
#[doc(hidden)]
pub mod testing {
    use super::*;

    pub struct PhoneSide {
        id: Id,
        open: Sealer,
        act: Sealer,
        answer: Sealer,
        events: Sealer,
    }

    pub fn hello(key: &[u8], ours: &Id) -> Vec<u8> {
        let proof = derive(key, &[], b"companion phone 1 hello", hkdf::HKDF_SHA256).unwrap();
        let proof = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, &proof), ours);
        [ours, proof.as_ref()].concat()
    }

    impl PhoneSide {
        pub fn new(key: &[u8], ours: &Id, id: Id) -> Self {
            let salt = [*ours, id].concat();
            let sealer = |what| Sealer::new(key, &salt, what).unwrap();
            PhoneSide {
                id,
                open: sealer(Use::Open),
                act: sealer(Use::Act),
                answer: sealer(Use::Answer),
                events: sealer(Use::Events),
            }
        }

        pub fn open(&self) -> Vec<u8> {
            [&self.id[..], &self.open.seal(0, "").unwrap()].concat()
        }

        /// `act`: JSON.
        pub fn press(&self, number: u64, clock: u64, act: &str) -> Vec<u8> {
            let sealed = self.act.seal(number, &format!("{{\"clock\":{clock},\"act\":{act}}}")).unwrap();
            [&self.id[..], &number.to_be_bytes(), &sealed].concat()
        }

        pub fn answer(&self, number: u64, sealed: &[u8]) -> Option<String> {
            text(self.answer.open(number, sealed)?)
        }

        pub fn event(&self, number: u64, sealed: &[u8]) -> Option<String> {
            text(self.events.open(number, sealed)?)
        }
    }

    fn text(bytes: Vec<u8>) -> Option<String> {
        String::from_utf8(bytes).ok().map(|t| t.trim_end().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::testing::PhoneSide;
    use super::*;
    use serde_json::Value;

    const KEY: [u8; 32] = [7; 32];
    const PHONE: Id = [1; RANDOM];
    const MAC: Id = [2; RANDOM];
    const PAUSE: &str = r#"{"do":"pauseAll"}"#;

    fn sessions() -> Sessions {
        Sessions::new(KEY.to_vec()).unwrap()
    }

    /// A phone with an open stream.
    fn paired(sessions: &mut Sessions, phone: Id, mac: Id, now: Instant) -> PhoneSide {
        sessions.hello(&testing::hello(&KEY, &phone), mac, now).unwrap();
        let side = PhoneSide::new(&KEY, &phone, mac);
        sessions.open(&side.open(), now).unwrap();
        side
    }

    fn hex(value: &Value) -> Vec<u8> {
        let text = value.as_str().unwrap();
        (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap()).collect()
    }

    fn vectors() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/phone-seal.json")).unwrap()
    }

    #[test]
    fn the_published_examples_come_out() {
        struct Length;
        impl hkdf::KeyType for Length {
            fn len(&self) -> usize {
                42
            }
        }
        let known = &vectors()["published"];
        let (h, c) = (&known["hkdf"], &known["cipher"]);
        assert_eq!(derive(&hex(&h["key"]), &hex(&h["salt"]), &hex(&h["info"]), Length).unwrap(), hex(&h["out"]));
        let key = LessSafeKey::new(UnboundKey::new(&CHACHA20_POLY1305, &hex(&c["key"])).unwrap());
        let mut data = c["text"].as_str().unwrap().as_bytes().to_vec();
        let nonce = Nonce::try_assume_unique_for_key(&hex(&c["nonce"])).unwrap();
        key.seal_in_place_append_tag(nonce, Aad::from(hex(&c["extra"])), &mut data).unwrap();
        assert_eq!(data, hex(&c["sealed"]));
    }

    #[test]
    fn both_sides_speak_the_same_language() {
        let ours = &vectors()["ours"];
        let (key, phone, mac) = (hex(&ours["key"]), hex(&ours["phone"]), hex(&ours["mac"]));
        let hello = testing::hello(&key, phone.as_slice().try_into().unwrap());
        assert_eq!(hello, [phone.clone(), hex(&ours["hello"])].concat());
        for m in ours["messages"].as_array().unwrap() {
            let what = match m["use"].as_str().unwrap() {
                "open" => Use::Open,
                "act" => Use::Act,
                "answer" => Use::Answer,
                _ => Use::Events,
            };
            let sealer = Sealer::new(&key, &[phone.clone(), mac.clone()].concat(), what).unwrap();
            let number = m["number"].as_u64().unwrap();
            assert_eq!(sealer.seal(number, m["text"].as_str().unwrap()).unwrap(), hex(&m["sealed"]), "{m}");
        }
    }

    #[test]
    fn only_who_knows_the_key_gets_a_session() {
        let (mut all, now) = (sessions(), Instant::now());
        let good = testing::hello(&KEY, &PHONE);
        let mut changed = good.clone();
        changed[0] ^= 1;
        for bad in [&[][..], &good[..32], &good[..63], &changed, &testing::hello(&[8; 32], &PHONE)] {
            assert!(all.hello(bad, MAC, now).is_none());
        }
        assert!(all.all.is_empty());
        assert!(all.hello(&good, MAC, now).is_some());
        // Who only copied the first message cannot open the stream.
        let guess = PhoneSide::new(&[8; 32], &PHONE, MAC);
        assert!(all.open(&guess.open(), now).is_none());
        assert!(all.open(&PhoneSide::new(&KEY, &PHONE, MAC).open(), now).is_some());
    }

    #[test]
    fn a_session_opens_once_and_in_time() {
        let (mut all, now) = (sessions(), Instant::now());
        all.hello(&testing::hello(&KEY, &PHONE), MAC, now).unwrap();
        let side = PhoneSide::new(&KEY, &PHONE, MAC);
        assert!(all.press(&side.press(0, 0, PAUSE), now).is_none(), "a button before the stream");
        assert!(all.open(&side.open(), now + OPEN_WITHIN).is_none());
        assert!(all.open(&side.open(), now).is_some());
        assert!(all.open(&side.open(), now).is_none(), "a copy");
        all.close(&MAC);
        assert!(all.open(&side.open(), now).is_none());
        assert!(all.press(&side.press(0, 0, PAUSE), now).is_none(), "a button after the stream");
    }

    #[test]
    fn a_button_works_once_in_order_and_unchanged() {
        let (mut all, now) = (sessions(), Instant::now());
        let side = paired(&mut all, PHONE, MAC, now);
        let presses: Vec<_> = (0..4).map(|n| side.press(n, 0, PAUSE)).collect();
        for i in [0, 40, 60] {
            let mut changed = presses[0].clone();
            changed[i] ^= 1;
            assert!(all.press(&changed, now).is_none(), "byte {i}");
        }
        assert!(all.press(&presses[0][..39], now).is_none());
        assert_eq!(all.press(&presses[0], now).unwrap().number, 0);
        assert!(all.press(&presses[0], now).is_none(), "a copy");
        // One got lost, and turns up later.
        assert!(all.press(&presses[2], now).is_some());
        assert!(all.press(&presses[1], now).is_none(), "out of order");
        // With another number on it.
        let mut moved = presses[1].clone();
        moved[39] = 3;
        assert!(all.press(&moved, now).is_none());
        assert!(all.press(&presses[3], now).is_some());
    }

    #[test]
    fn a_button_that_was_held_up_does_nothing() {
        let (mut all, now) = (sessions(), Instant::now());
        let side = paired(&mut all, PHONE, MAC, now);
        let late = now + Duration::from_millis(MAX_AGE_MS + 1);
        assert!(all.press(&side.press(0, 0, PAUSE), late).is_none());
        assert!(all.press(&side.press(1, 5_000, PAUSE), late).is_some());
        assert!(all.press(&side.press(2, 90_000, PAUSE), late).is_none(), "from the future");
    }

    #[test]
    fn sessions_and_directions_do_not_mix() {
        let (mut all, now) = (sessions(), Instant::now());
        let one = paired(&mut all, PHONE, MAC, now);
        // The same phone again with the same random part: Companion's own part still makes it new.
        let two = paired(&mut all, PHONE, [3; RANDOM], now);
        let mut mixed = one.press(0, 0, PAUSE);
        mixed[..RANDOM].copy_from_slice(&[3; RANDOM]);
        assert!(all.press(&mixed, now).is_none());
        // What Companion sends does not open as a button, or the other way round.
        let press = all.press(&two.press(0, 0, PAUSE), now).unwrap();
        let answer = press.answer.seal(0, "{\"clock\":0}").unwrap();
        assert!(two.answer(0, &answer).is_some());
        assert!(
            two.answer(1, &answer).is_none() && two.event(0, &answer).is_none() && one.answer(0, &answer).is_none()
        );
        let back = [&[3; RANDOM][..], &1u64.to_be_bytes(), &answer].concat();
        assert!(all.press(&back, now).is_none());
    }

    #[test]
    fn waiting_sessions_are_few_and_never_push_out_a_phone() {
        let (mut all, now) = (sessions(), Instant::now());
        let side = paired(&mut all, PHONE, MAC, now);
        for i in 0..200u8 {
            let at = now + Duration::from_millis(u64::from(i));
            all.hello(&testing::hello(&KEY, &PHONE), [i.wrapping_add(10); RANDOM], at).unwrap();
        }
        assert!(all.all.len() <= MAX_WAITING + 1, "{}", all.all.len());
        assert!(all.press(&side.press(0, 0, PAUSE), now).is_some());
        all.hello(&testing::hello(&KEY, &PHONE), [250; RANDOM], now + OPEN_WITHIN * 2).unwrap();
        assert_eq!(all.all.len(), 2);
    }

    #[test]
    fn the_length_does_not_tell_which_button() {
        let side = PhoneSide::new(&KEY, &PHONE, MAC);
        let jump = r#"{"do":"jump","at":1766570000000,"before":120}"#;
        assert_eq!(side.press(0, 0, PAUSE).len(), side.press(u64::MAX, 86_400_000, jump).len());
    }
}
