//! The pairing relay of « Ajouter un appareil » by a short code (TS-3, `docs/TEAM-SERVER.md` §3.4).
//!
//! Two desktops of one member, without a camera: the device already in the team shows a code of 10 characters, typed
//! on the new one. The code is the password of a PAKE (SPAKE2) between the two, and this relay carries its four
//! messages, blind, in memory:
//!
//! 1. the device in the team opens a **slot** with its first message (`POST /v1/pair`, signed in): the server gives the
//!    slot's five characters, the head of the code; the other five never reach the server;
//! 2. the new device, not enrolled yet, reads that message (`GET /v1/pair/<slot>`) and leaves its own and its key
//!    confirmation (`POST /v1/pair/<slot>/try`), and gets a **token of the try** (128 bits). **One try per slot**: a
//!    second is refused, so a wrong code (or a guess) costs the slot, and a new code is needed;
//! 3. the device in the team reads the try, checks the confirmation, and leaves its answer, sealed under the key the
//!    PAKE gave (`POST /v1/pair/<slot>/answer`), or closes the slot on a wrong code (`DELETE`);
//! 4. the new device takes the answer with the token of its try (`POST /v1/pair/<slot>/take`), and the slot is gone.
//!
//! The server sees the PAKE's messages and a sealed answer: neither gives the code, even to a dictionary offline
//! (that is what a PAKE is for), and the answer opens under the key of the right code only. A slot lives 10 minutes.
//!
//! **Hard to find** (SR2-05): a slot is one of 32^5 (33 million), a few thousand open at most, and the steps without a
//! session (the message, the try) have their own rate by address (`Rates::pairing`); the answer goes only with the
//! token of the try, so that reading it is not a matter of finding the slot.
//!
//! **At the level of the account** (MT-8, `docs/TEAM-MULTI.md` §3.3): the same relay, a slot opened by a device for
//! its account (`/v2/accounts/devices/pair…`). Its answer leaves, beside the sealed answer, a **grant**: the SHA-256 of
//! a token drawn by the device (the token itself is in the sealed answer, which the server cannot open), and the teams
//! the device names. The new device, with the token, enters the account and those teams at once
//! (`POST /v2/accounts/devices`), once, within the slot's 10 minutes.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::util::{random, Id};

/// The bytes of a try's token: 128 bits.
pub const TOKEN_BYTES: usize = 16;

pub(crate) fn digest(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

/// The characters of a code: Crockford's base 32 (no I, L, O, U), read aloud and typed without doubt.
pub const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// A slot's characters: the head of the code, which the server chooses.
pub const SLOT_LEN: usize = 5;

pub const TTL: Duration = Duration::from_secs(600);

/// At most so many slots open at once on the server, and per team.
const MAX_SLOTS: usize = 4096;
const MAX_PER_TEAM: usize = 4;

/// The largest message of the PAKE (SPAKE2's are 33 bytes), confirmation and answer.
pub const MAX_MESSAGE: usize = 256;
pub const MAX_ANSWER: usize = 4096;

/// The new device's try: its PAKE message and its key confirmation.
pub type Try = (Vec<u8>, Vec<u8>);

struct Slot {
    /// The team the slot is for, or the account (MT-8): what `MAX_PER_TEAM` counts.
    scope: Id,
    device: Id,
    message: Vec<u8>,
    tried: Option<Try>,
    /// The SHA-256 of the token of the try.
    token: Option<[u8; 32]>,
    answer: Option<Vec<u8>>,
    until: Instant,
}

/// What a step of the relay can refuse.
#[derive(Debug, PartialEq, Eq)]
pub enum PairError {
    /// No such slot, or its time is over, or it was closed.
    Gone,
    /// The slot had its try already.
    Tried,
    /// The slot is another device's.
    NotYours,
    /// Too many slots open.
    Full,
}

/// The new device's entry into an account (MT-8): left with the answer of an account's slot, taken once with its
/// token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub account: Id,
    /// The device that opened the slot: the new one enters the teams it is in, with its role there.
    pub by: Id,
    pub teams: Vec<Id>,
    until: Instant,
}

/// At most so many teams in a grant.
pub const MAX_GRANT_TEAMS: usize = 64;

/// What the device that opened an account's slot leaves after the try: its sealed answer, and the grant.
pub struct AccountAnswer {
    pub sealed: Vec<u8>,
    /// The SHA-256 of the token the sealed answer holds.
    pub token_hash: [u8; 32],
    pub teams: Vec<Id>,
}

#[derive(Default)]
pub struct Pairs {
    slots: Mutex<HashMap<String, Slot>>,
    /// By the SHA-256 of their token.
    grants: Mutex<HashMap<[u8; 32], Grant>>,
    /// The grants given up (ESC-909), by the same hash and their account: never left, nor taken, again. Kept longer than
    /// a slot lives.
    given_up: Mutex<HashMap<([u8; 32], Id), Instant>>,
}

fn slot_name() -> String {
    random::<SLOT_LEN>()
        .iter()
        .map(|b| ALPHABET[(*b as usize) % 32] as char)
        .collect()
}

/// A slot's characters as typed: upper case, `O` read as `0`, `I` and `L` as `1`.
pub fn normalize(slot: &str) -> String {
    slot.trim()
        .chars()
        .map(|c| match c.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            c => c,
        })
        .collect()
}

impl Pairs {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Slot>> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn live<'a>(map: &'a mut HashMap<String, Slot>, slot: &str) -> Result<&'a mut Slot, PairError> {
        let now = Instant::now();
        match map.get_mut(&normalize(slot)) {
            Some(s) if s.until > now => Ok(s),
            _ => Err(PairError::Gone),
        }
    }

    /// Opens a slot for `device` of `scope` (its team, or its account) with the PAKE's first message.
    pub fn open(&self, scope: Id, device: Id, message: Vec<u8>) -> Result<String, PairError> {
        let mut map = self.lock();
        let now = Instant::now();
        map.retain(|_, s| s.until > now);
        if map.len() >= MAX_SLOTS
            || map.values().filter(|s| s.scope == scope).count() >= MAX_PER_TEAM
        {
            return Err(PairError::Full);
        }
        // A free name: 33 million of them, a few thousand open at most.
        let name = loop {
            let n = slot_name();
            if !map.contains_key(&n) {
                break n;
            }
        };
        map.insert(
            name.clone(),
            Slot {
                scope,
                device,
                message,
                tried: None,
                token: None,
                answer: None,
                until: now + TTL,
            },
        );
        Ok(name)
    }

    /// The first message, for the new device.
    pub fn message(&self, slot: &str) -> Result<Vec<u8>, PairError> {
        let mut map = self.lock();
        Ok(Self::live(&mut map, slot)?.message.clone())
    }

    /// The new device's try: once. Gives the token of the try (128 bits, in hexadecimal), which takes the answer.
    pub fn try_once(
        &self,
        slot: &str,
        message: Vec<u8>,
        confirm: Vec<u8>,
    ) -> Result<String, PairError> {
        let mut map = self.lock();
        let s = Self::live(&mut map, slot)?;
        if s.tried.is_some() {
            return Err(PairError::Tried);
        }
        let token = hex::encode(random::<TOKEN_BYTES>());
        s.tried = Some((message, confirm));
        s.token = Some(digest(&token));
        Ok(token)
    }

    /// The try, for the device that opened the slot; None while there is none.
    pub fn tried(&self, slot: &str, device: &Id) -> Result<Option<Try>, PairError> {
        let mut map = self.lock();
        let s = Self::live(&mut map, slot)?;
        if s.device != *device {
            return Err(PairError::NotYours);
        }
        Ok(s.tried.clone())
    }

    /// The sealed answer of the device that opened the slot, after a try.
    pub fn answer(&self, slot: &str, device: &Id, sealed: Vec<u8>) -> Result<(), PairError> {
        let mut map = self.lock();
        let s = Self::live(&mut map, slot)?;
        if s.device != *device {
            return Err(PairError::NotYours);
        }
        if s.tried.is_none() {
            return Err(PairError::Gone);
        }
        s.answer = Some(sealed);
        Ok(())
    }

    /// The answer, taken once by the new device with the token of its try: the slot goes with it. None while there is
    /// none. Another token: [`PairError::NotYours`], and the slot stays.
    pub fn take_answer(&self, slot: &str, token: &str) -> Result<Option<Vec<u8>>, PairError> {
        let mut map = self.lock();
        let key = normalize(slot);
        let s = Self::live(&mut map, &key)?;
        if s.token != Some(digest(token)) {
            return Err(PairError::NotYours);
        }
        let Some(answer) = s.answer.take() else {
            return Ok(None);
        };
        map.remove(&key);
        Ok(Some(answer))
    }

    /// Closes a slot (a wrong code, or the user gave up): by the device that opened it.
    pub fn close(&self, slot: &str, device: &Id) -> Result<(), PairError> {
        let mut map = self.lock();
        let key = normalize(slot);
        let s = Self::live(&mut map, &key)?;
        if s.device != *device {
            return Err(PairError::NotYours);
        }
        map.remove(&key);
        Ok(())
    }

    /// The answer of an account's slot (MT-8), with its grant: the SHA-256 of the token the sealed answer holds, and
    /// the teams the new device enters. It lives as the slot did, and is taken once ([`Pairs::take_grant`]).
    pub fn answer_account(
        &self,
        slot: &str,
        device: &Id,
        account: Id,
        answer: AccountAnswer,
    ) -> Result<(), PairError> {
        let mut map = self.lock();
        let s = Self::live(&mut map, slot)?;
        if s.device != *device || s.scope != account {
            return Err(PairError::NotYours);
        }
        if s.tried.is_none() {
            return Err(PairError::Gone);
        }
        let until = s.until;
        if self.is_given_up(&answer.token_hash, &account) {
            return Err(PairError::Gone);
        }
        let mut grants = self.grants.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        grants.retain(|_, g| g.until > now);
        if grants.len() >= MAX_SLOTS {
            return Err(PairError::Full);
        }
        grants.insert(
            answer.token_hash,
            Grant {
                account,
                by: *device,
                teams: answer.teams,
                until,
            },
        );
        s.answer = Some(answer.sealed);
        Ok(())
    }

    /// The grant of a token, once: None when there is none, or its time is over.
    pub fn take_grant(&self, token: &str) -> Option<Grant> {
        let mut grants = self.grants.lock().unwrap_or_else(|e| e.into_inner());
        let grant = grants.remove(&digest(token))?;
        (grant.until > Instant::now()).then_some(grant)
    }

    /// Gives up a grant of `account`: its token enters nothing any more, taken or not yet, even by a request under way
    /// ([`Pairs::is_given_up`], read again once the device is made).
    pub fn give_up(&self, hash: [u8; 32], account: &Id) {
        let now = Instant::now();
        {
            let mut up = self.given_up.lock().unwrap_or_else(|e| e.into_inner());
            up.retain(|_, until| *until > now);
            // Twice a slot's time: a grant may be left at the end of it.
            if up.len() < MAX_SLOTS {
                up.insert((hash, *account), now + 2 * TTL);
            }
        }
        let mut grants = self.grants.lock().unwrap_or_else(|e| e.into_inner());
        if grants.get(&hash).is_some_and(|g| g.account == *account) {
            grants.remove(&hash);
        }
    }

    pub fn is_given_up(&self, hash: &[u8; 32], account: &Id) -> bool {
        self.given_up
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(*hash, *account))
            .is_some_and(|until| *until > Instant::now())
    }

    /// Forgets the slots and the grants whose time is over.
    pub fn sweep(&self) {
        let now = Instant::now();
        self.lock().retain(|_, s| s.until > now);
        self.grants
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, g| g.until > now);
        self.given_up
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|_, until| *until > now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_takes_one_try_and_gives_its_answer_once() {
        let pairs = Pairs::default();
        let (team, a) = ([1; 16], [2; 16]);
        let slot = pairs.open(team, a, b"m1".to_vec()).unwrap();
        assert_eq!(slot.len(), SLOT_LEN);
        assert_eq!(pairs.message(&slot.to_lowercase()).unwrap(), b"m1");
        assert_eq!(pairs.tried(&slot, &a).unwrap(), None);
        assert_eq!(pairs.answer(&slot, &a, b"x".to_vec()), Err(PairError::Gone));
        let token = pairs
            .try_once(&slot, b"m2".to_vec(), b"c".to_vec())
            .unwrap();
        assert_eq!(token.len(), 2 * TOKEN_BYTES);
        assert_eq!(
            pairs.try_once(&slot, b"m3".to_vec(), b"c".to_vec()),
            Err(PairError::Tried)
        );
        assert_eq!(pairs.tried(&slot, &[9; 16]), Err(PairError::NotYours));
        assert_eq!(pairs.take_answer(&slot, &token).unwrap(), None);
        pairs.answer(&slot, &a, b"sealed".to_vec()).unwrap();
        // SR2-05: the answer goes with the token of the try only; another leaves it in place.
        assert_eq!(
            pairs.take_answer(&slot, &"0".repeat(32)),
            Err(PairError::NotYours)
        );
        assert_eq!(
            pairs.take_answer(&slot, "").unwrap_err(),
            PairError::NotYours
        );
        assert_eq!(
            pairs.take_answer(&slot, &token).unwrap().unwrap(),
            b"sealed"
        );
        assert_eq!(pairs.take_answer(&slot, &token), Err(PairError::Gone));
    }

    #[test]
    fn a_team_opens_few_slots_and_a_closed_one_is_gone() {
        let pairs = Pairs::default();
        let slots: Vec<_> = (0..MAX_PER_TEAM)
            .map(|_| pairs.open([1; 16], [2; 16], vec![1]).unwrap())
            .collect();
        assert_eq!(pairs.open([1; 16], [2; 16], vec![1]), Err(PairError::Full));
        assert!(pairs.open([3; 16], [4; 16], vec![1]).is_ok());
        pairs.close(&slots[0], &[2; 16]).unwrap();
        assert_eq!(pairs.message(&slots[0]), Err(PairError::Gone));
    }

    /// The relay holds `MAX_SLOTS` slots in all (TS-18), whatever the teams: past it, a new one waits.
    #[test]
    fn the_relay_holds_a_bounded_number_of_slots() {
        let pairs = Pairs::default();
        for n in 0..MAX_SLOTS {
            let mut team = [0u8; 16];
            team[..8].copy_from_slice(&((n / MAX_PER_TEAM) as u64).to_be_bytes());
            pairs.open(team, [2; 16], vec![1]).unwrap();
        }
        assert_eq!(
            pairs.open([0xff; 16], [2; 16], vec![1]),
            Err(PairError::Full)
        );
    }

    /// MT-8: an account's slot leaves its grant with its answer, after the try, by the device that opened it; the token
    /// takes it once.
    #[test]
    fn an_account_slot_leaves_a_grant_taken_once() {
        let pairs = Pairs::default();
        let (account, a, team) = ([1; 16], [2; 16], [3; 16]);
        let slot = pairs.open(account, a, b"m1".to_vec()).unwrap();
        let token = "f".repeat(32);
        let answer = || AccountAnswer {
            sealed: b"s".to_vec(),
            token_hash: digest(&token),
            teams: vec![team],
        };
        assert_eq!(
            pairs.answer_account(&slot, &a, account, answer()),
            Err(PairError::Gone),
            "no try yet"
        );
        let tried = pairs
            .try_once(&slot, b"m2".to_vec(), b"c".to_vec())
            .unwrap();
        assert_eq!(
            pairs.answer_account(&slot, &[9; 16], account, answer()),
            Err(PairError::NotYours)
        );
        assert_eq!(
            pairs.answer_account(&slot, &a, [8; 16], answer()),
            Err(PairError::NotYours),
            "another account's slot"
        );
        assert!(pairs.take_grant(&token).is_none());
        pairs.answer_account(&slot, &a, account, answer()).unwrap();
        assert!(pairs.take_grant(&"e".repeat(32)).is_none());
        let grant = pairs.take_grant(&token).unwrap();
        assert_eq!(
            (grant.account, grant.by, grant.teams),
            (account, a, vec![team])
        );
        assert!(pairs.take_grant(&token).is_none(), "once");
        assert_eq!(pairs.take_answer(&slot, &tried).unwrap().unwrap(), b"s");
    }

    /// ESC-909: a grant given up is neither taken, nor left again.
    #[test]
    fn a_grant_given_up_enters_nothing() {
        let pairs = Pairs::default();
        let (account, a) = ([1; 16], [2; 16]);
        let slot = pairs.open(account, a, b"m1".to_vec()).unwrap();
        pairs
            .try_once(&slot, b"m2".to_vec(), b"c".to_vec())
            .unwrap();
        let answer = |token: &str| AccountAnswer {
            sealed: b"s".to_vec(),
            token_hash: digest(token),
            teams: Vec::new(),
        };
        pairs
            .answer_account(&slot, &a, account, answer("one"))
            .unwrap();
        pairs.give_up(digest("one"), &[9; 16]);
        assert!(
            !pairs.is_given_up(&digest("one"), &account),
            "another account's word is nothing here"
        );
        pairs.give_up(digest("one"), &account);
        assert!(pairs.take_grant("one").is_none());
        assert_eq!(
            pairs.answer_account(&slot, &a, account, answer("one")),
            Err(PairError::Gone)
        );
        pairs
            .answer_account(&slot, &a, account, answer("two"))
            .unwrap();
        assert!(pairs.take_grant("two").is_some());
    }

    #[test]
    fn a_typed_slot_reads_o_as_zero_and_i_l_as_one() {
        assert_eq!(normalize(" o1l "), "011");
        assert_eq!(normalize("ab9"), "AB9");
    }

    /// SR2-05: a slot is five characters of the alphabet, so that the open ones are a few among 33 million.
    #[test]
    fn a_slot_is_one_among_many() {
        let pairs = Pairs::default();
        let mut seen = std::collections::HashSet::new();
        for n in 0..200u64 {
            let mut team = [0u8; 16];
            team[..8].copy_from_slice(&n.to_be_bytes());
            let slot = pairs.open(team, [2; 16], vec![1]).unwrap();
            assert_eq!(slot.len(), SLOT_LEN);
            assert!(slot.bytes().all(|b| ALPHABET.contains(&b)));
            seen.insert(slot);
        }
        assert_eq!(seen.len(), 200);
        assert_eq!(32u64.pow(SLOT_LEN as u32), 33_554_432);
    }
}
