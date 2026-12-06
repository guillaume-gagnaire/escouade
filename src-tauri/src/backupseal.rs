//! A server's backup sealed on the computer (ESC-35, docs/REMOTE.md « Sauvegarder le serveur »): the archive the server
//! streams (`server::backup`) is encrypted here, on the computer that saves it, under a passphrase typed on that
//! computer; the server never sees the passphrase and never writes the archive.
//!
//! The file (`.escouade-backup`): a first line `ESCOUADE-BACKUP 1`, a second line of JSON (`Head`: the KDF, its rounds
//! and salt, the cipher, the server's name and version, when), then frames, each a big-endian `u32` length and a block
//! of the archive sealed. The key is PBKDF2-HMAC-SHA256 of the passphrase ([`ROUNDS`] rounds, a salt of 16 bytes drawn
//! for this file); each block is ChaCha20-Poly1305 (ring, as TLS's), its nonce the block's number (11 bytes, big-endian)
//! then a byte that says the last block (age's STREAM): a block taken away, moved or cut off opens nothing. The head is
//! each block's associated data: a head changed opens nothing either. A key drawn for each file (its salt) makes the
//! counter a safe nonce.
//!
//! What it holds once opened ([`Unsealer`]): the server's `tar.gz`, as it came.

use anyhow::{anyhow, bail, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, CHACHA20_POLY1305, NONCE_LEN};
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::num::NonZeroU32;

/// The first line of the file.
pub const MAGIC: &str = "ESCOUADE-BACKUP 1";
/// The rounds of PBKDF2 a passphrase goes through (OWASP's advice for HMAC-SHA256, as the team's signing key).
pub const ROUNDS: u32 = 600_000;
/// The fewest a file may say: below, it was not made by Escouade.
pub const MIN_ROUNDS: u32 = 1_000;
/// The shortest passphrase.
pub const MIN_PASSPHRASE: usize = 12;
/// The bytes of the archive in a block.
pub const BLOCK: usize = 1 << 20;
/// The tag of a sealed block.
const TAG: usize = 16;
/// The longest head line read back.
const MAX_HEAD: usize = 8 * 1024;

/// What the second line says.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Head {
    pub v: u32,
    pub kdf: String,
    pub rounds: u32,
    pub salt: String,
    pub aead: String,
    /// What the blocks hold once opened.
    pub content: String,
    /// The server's name, as the computer knows it.
    pub server: String,
    /// The server's version.
    pub version: String,
    /// When (ms).
    pub at: i64,
}

fn derive(passphrase: &str, salt: &[u8], rounds: u32) -> Result<LessSafeKey> {
    let rounds = NonZeroU32::new(rounds).ok_or_else(|| anyhow!("no rounds"))?;
    let mut key = [0u8; 32];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA256,
        rounds,
        salt,
        passphrase.as_bytes(),
        &mut key,
    );
    let unbound = UnboundKey::new(&CHACHA20_POLY1305, &key).map_err(|_| anyhow!("bad key"));
    key.fill(0);
    Ok(LessSafeKey::new(unbound?))
}

fn nonce(counter: u64, last: bool) -> Nonce {
    let mut n = [0u8; NONCE_LEN];
    n[3..11].copy_from_slice(&counter.to_be_bytes());
    n[11] = u8::from(last);
    Nonce::assume_unique_for_key(n)
}

/// Whether `passphrase` is long enough, said as the screen says it.
pub fn check_passphrase(passphrase: &str) -> Result<()> {
    if passphrase.chars().count() < MIN_PASSPHRASE {
        bail!(tr!(
            "Une phrase de passe de 12 caractères au moins.",
            "A passphrase of 12 characters at least."
        ));
    }
    Ok(())
}

/// Seals an archive into `out`, block by block, as its bytes come.
pub struct Sealer<W: Write> {
    out: W,
    key: LessSafeKey,
    aad: Vec<u8>,
    counter: u64,
    buf: Vec<u8>,
    /// The archive's bytes taken in.
    pub plain: u64,
    /// The file's bytes written.
    pub written: u64,
}

impl<W: Write> Sealer<W> {
    /// The head written to `out` (the KDF of `rounds` rounds: [`ROUNDS`] for a real file, fewer in a test); the blocks
    /// follow with [`Sealer::write`].
    pub fn with_rounds(
        mut out: W,
        passphrase: &str,
        server: &str,
        version: &str,
        rounds: u32,
    ) -> Result<Self> {
        check_passphrase(passphrase)?;
        let mut salt = [0u8; 16];
        getrandom::fill(&mut salt).map_err(|e| anyhow!("random: {e}"))?;
        let head = Head {
            v: 1,
            kdf: "pbkdf2-hmac-sha256".into(),
            rounds,
            salt: B64.encode(salt),
            aead: "chacha20-poly1305".into(),
            content: "tar.gz".into(),
            server: server.replace(['\n', '\r'], " "),
            version: version.into(),
            at: chrono::Utc::now().timestamp_millis(),
        };
        let line = serde_json::to_string(&head)?;
        let key = derive(passphrase, &salt, rounds)?;
        out.write_all(MAGIC.as_bytes())?;
        out.write_all(b"\n")?;
        out.write_all(line.as_bytes())?;
        out.write_all(b"\n")?;
        let written = (MAGIC.len() + line.len() + 2) as u64;
        Ok(Self {
            out,
            key,
            aad: line.into_bytes(),
            counter: 0,
            buf: Vec::with_capacity(BLOCK),
            plain: 0,
            written,
        })
    }

    fn seal(&mut self, block: Vec<u8>, last: bool) -> Result<()> {
        let mut block = block;
        self.key
            .seal_in_place_append_tag(nonce(self.counter, last), Aad::from(&self.aad), &mut block)
            .map_err(|_| anyhow!("seal"))?;
        self.counter += 1;
        let len = u32::try_from(block.len()).context("block")?;
        self.out.write_all(&len.to_be_bytes())?;
        self.out.write_all(&block)?;
        self.written += 4 + block.len() as u64;
        Ok(())
    }

    /// Bytes of the archive, sealed by whole blocks.
    pub fn write(&mut self, mut bytes: &[u8]) -> Result<()> {
        self.plain += bytes.len() as u64;
        while !bytes.is_empty() {
            let room = BLOCK - self.buf.len();
            let take = room.min(bytes.len());
            self.buf.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            // A full block goes once more bytes come: the last block is the one `finish` seals.
            if self.buf.len() == BLOCK && !bytes.is_empty() {
                let block = std::mem::replace(&mut self.buf, Vec::with_capacity(BLOCK));
                self.seal(block, false)?;
            }
        }
        Ok(())
    }

    /// The last block sealed as the last, the file flushed. Its writer back.
    pub fn finish(mut self) -> Result<W> {
        let block = std::mem::take(&mut self.buf);
        self.seal(block, true)?;
        self.out.flush()?;
        Ok(self.out)
    }
}

/// The head of a sealed file and the rest of it, its passphrase not asked yet.
pub fn read_head<R: Read>(input: &mut R) -> Result<(Head, Vec<u8>)> {
    let bad = || {
        anyhow!(tr!(
            "Ce fichier n’est pas une sauvegarde d’Escouade.",
            "This file is not a backup of Escouade."
        ))
    };
    let mut lines = Vec::new();
    let mut byte = [0u8; 1];
    let mut newlines = 0;
    while newlines < 2 {
        if lines.len() > MAX_HEAD || input.read(&mut byte)? == 0 {
            return Err(bad());
        }
        if byte[0] == b'\n' {
            newlines += 1;
        }
        lines.push(byte[0]);
    }
    let text = std::str::from_utf8(&lines).map_err(|_| bad())?;
    let mut it = text.split('\n');
    if it.next() != Some(MAGIC) {
        return Err(bad());
    }
    let line = it.next().ok_or_else(bad)?;
    let head: Head = serde_json::from_str(line).map_err(|_| bad())?;
    if head.v != 1
        || head.kdf != "pbkdf2-hmac-sha256"
        || head.aead != "chacha20-poly1305"
        || head.rounds < MIN_ROUNDS
    {
        return Err(bad());
    }
    Ok((head, line.as_bytes().to_vec()))
}

/// Opens a sealed file with its passphrase, block by block.
pub struct Unsealer<R: Read> {
    /// What the file's head says (the server, its version, when).
    pub head: Head,
    input: R,
    key: LessSafeKey,
    aad: Vec<u8>,
    counter: u64,
    done: bool,
}

fn wrong() -> anyhow::Error {
    anyhow!(tr!(
        "Phrase de passe fausse, ou fichier abîmé : rien n’a été ouvert.",
        "Wrong passphrase, or a damaged file: nothing was opened."
    ))
}

impl<R: Read> Unsealer<R> {
    pub fn new(mut input: R, passphrase: &str) -> Result<Self> {
        let (head, aad) = read_head(&mut input)?;
        let salt = B64.decode(&head.salt).map_err(|_| wrong())?;
        let key = derive(passphrase, &salt, head.rounds)?;
        Ok(Self {
            head,
            input,
            key,
            aad,
            counter: 0,
            done: false,
        })
    }

    /// The next block opened, none after the last. A wrong passphrase, a block changed, moved or missing, or a file
    /// cut short: an error.
    pub fn next_block(&mut self) -> Result<Option<Vec<u8>>> {
        if self.done {
            // Anything after the last block is not ours.
            let mut extra = [0u8; 1];
            if self.input.read(&mut extra)? != 0 {
                return Err(wrong());
            }
            return Ok(None);
        }
        let mut len = [0u8; 4];
        if let Err(e) = self.input.read_exact(&mut len) {
            return if e.kind() == std::io::ErrorKind::UnexpectedEof {
                Err(wrong())
            } else {
                Err(e.into())
            };
        }
        let len = u32::from_be_bytes(len) as usize;
        if !(TAG..=BLOCK + TAG).contains(&len) {
            return Err(wrong());
        }
        let mut block = vec![0u8; len];
        self.input.read_exact(&mut block).map_err(|_| wrong())?;
        // The last block is the one that opens as the last: try it as a middle one first.
        for last in [false, true] {
            let mut copy = block.clone();
            if let Ok(plain) =
                self.key
                    .open_in_place(nonce(self.counter, last), Aad::from(&self.aad), &mut copy)
            {
                let n = plain.len();
                copy.truncate(n);
                self.counter += 1;
                self.done = last;
                return Ok(Some(copy));
            }
        }
        Err(wrong())
    }

    /// Every block opened into `out`. The bytes written.
    pub fn copy_to<W: Write>(mut self, out: &mut W) -> Result<u64> {
        let mut n = 0u64;
        while let Some(b) = self.next_block()? {
            out.write_all(&b)?;
            n += b.len() as u64;
        }
        if !self.done {
            return Err(wrong());
        }
        Ok(n)
    }
}

// ---------- the files of the computer (the window's commands `backup_seal_*`, `backup_unseal`) ----------

/// A file kept: where, and its bytes.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub path: String,
    pub bytes: u64,
}

/// A sealed file being written: beside its place (`.part`) until it is whole.
struct Open {
    sealer: Sealer<std::io::BufWriter<std::fs::File>>,
    path: std::path::PathBuf,
    part: std::path::PathBuf,
}

static OPEN: std::sync::Mutex<Option<std::collections::HashMap<String, Open>>> =
    std::sync::Mutex::new(None);

fn open_files() -> std::sync::MutexGuard<'static, Option<std::collections::HashMap<String, Open>>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

fn part_of(path: &std::path::Path) -> std::path::PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    path.with_file_name(name)
}

/// The sealed file `path` begun (its head written beside it); its handle.
pub fn open_file(
    path: &std::path::Path,
    passphrase: &str,
    server: &str,
    version: &str,
) -> Result<String> {
    open_file_with(path, passphrase, server, version, ROUNDS)
}

/// [`open_file`] with `rounds`: what a test does.
pub fn open_file_with(
    path: &std::path::Path,
    passphrase: &str,
    server: &str,
    version: &str,
    rounds: u32,
) -> Result<String> {
    check_passphrase(passphrase)?;
    if path.file_name().is_none() {
        bail!(tr!("Aucun fichier choisi.", "No file chosen."));
    }
    let part = part_of(path);
    let file = std::fs::File::create(&part).with_context(|| part.display().to_string())?;
    let sealer = match Sealer::with_rounds(
        std::io::BufWriter::with_capacity(BLOCK, file),
        passphrase,
        server,
        version,
        rounds,
    ) {
        Ok(s) => s,
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
    };
    let handle = uuid::Uuid::new_v4().simple().to_string();
    open_files().get_or_insert_with(Default::default).insert(
        handle.clone(),
        Open {
            sealer,
            path: path.to_path_buf(),
            part,
        },
    );
    Ok(handle)
}

fn gone() -> anyhow::Error {
    anyhow!(tr!(
        "Cette sauvegarde n’est plus ouverte.",
        "This backup is no longer open."
    ))
}

/// Bytes of the archive sealed into the file of `handle`; the archive's bytes so far.
pub fn write_file(handle: &str, bytes: &[u8]) -> Result<u64> {
    let mut all = open_files();
    let open = all
        .as_mut()
        .and_then(|m| m.get_mut(handle))
        .ok_or_else(gone)?;
    open.sealer.write(bytes)?;
    Ok(open.sealer.plain)
}

/// The file of `handle` ended: sealed whole and put in its place (`keep`), else removed.
pub fn finish_file(handle: &str, keep: bool) -> Result<Option<Saved>> {
    let open = open_files()
        .as_mut()
        .and_then(|m| m.remove(handle))
        .ok_or_else(gone)?;
    if !keep {
        drop(open.sealer);
        let _ = std::fs::remove_file(&open.part);
        return Ok(None);
    }
    let kept = (|| -> Result<u64> {
        let written = open.sealer.written;
        let file = open
            .sealer
            .finish()?
            .into_inner()
            .map_err(|e| anyhow!("{}", e.error()))?;
        file.sync_all()?;
        drop(file);
        let size = std::fs::metadata(&open.part)?.len();
        debug_assert!(size >= written);
        std::fs::rename(&open.part, &open.path)?;
        Ok(size)
    })();
    match kept {
        Ok(bytes) => Ok(Some(Saved {
            path: open.path.display().to_string(),
            bytes,
        })),
        Err(e) => {
            let _ = std::fs::remove_file(&open.part);
            Err(e)
        }
    }
}

/// The sealed backup `from` opened into the `tar.gz` `to` (beside it until whole); nothing left when it fails.
pub fn unseal_file(
    from: &std::path::Path,
    to: &std::path::Path,
    passphrase: &str,
) -> Result<Saved> {
    let input = std::fs::File::open(from).with_context(|| from.display().to_string())?;
    let u = Unsealer::new(std::io::BufReader::with_capacity(BLOCK, input), passphrase)?;
    let part = part_of(to);
    let done = (|| -> Result<u64> {
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
        let n = u.copy_to(&mut out)?;
        out.into_inner()
            .map_err(|e| anyhow!("{}", e.error()))?
            .sync_all()?;
        std::fs::rename(&part, to)?;
        Ok(n)
    })();
    match done {
        Ok(bytes) => Ok(Saved {
            path: to.display().to_string(),
            bytes,
        }),
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

// ---------- a sealed backup read by blocks, for a restoration (ESC-78) ----------

/// A sealed backup opened for a restoration: what its head says, its size, its handle.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Reading {
    pub handle: String,
    pub server: String,
    pub version: String,
    pub at: i64,
    /// The sealed file's bytes: the archive's, at most.
    pub size: u64,
}

struct Read1 {
    unsealer: Unsealer<std::io::BufReader<std::fs::File>>,
    /// The first block, opened to check the passphrase.
    first: Option<Vec<u8>>,
}

static READING: std::sync::Mutex<Option<std::collections::HashMap<String, Read1>>> =
    std::sync::Mutex::new(None);

fn readings() -> std::sync::MutexGuard<'static, Option<std::collections::HashMap<String, Read1>>> {
    READING.lock().unwrap_or_else(|e| e.into_inner())
}

/// The sealed backup `from` opened with `passphrase`, its first block opened already: a wrong passphrase is said
/// now, before anything is sent. Its head and handle.
pub fn read_open(from: &std::path::Path, passphrase: &str) -> Result<Reading> {
    let file = std::fs::File::open(from).with_context(|| from.display().to_string())?;
    let size = file.metadata()?.len();
    let mut unsealer = Unsealer::new(std::io::BufReader::with_capacity(BLOCK, file), passphrase)?;
    let first = unsealer.next_block()?.ok_or_else(wrong)?;
    let handle = uuid::Uuid::new_v4().simple().to_string();
    let reading = Reading {
        handle: handle.clone(),
        server: unsealer.head.server.clone(),
        version: unsealer.head.version.clone(),
        at: unsealer.head.at,
        size,
    };
    readings().get_or_insert_with(Default::default).insert(
        handle,
        Read1 {
            unsealer,
            first: Some(first),
        },
    );
    Ok(reading)
}

/// The next bytes of the archive of `handle`, never empty but at its end, which its last block proves: a file cut short
/// or changed is an error, never an end.
pub fn read_next(handle: &str) -> Result<Vec<u8>> {
    let mut all = readings();
    let r = all
        .as_mut()
        .and_then(|m| m.get_mut(handle))
        .ok_or_else(gone)?;
    if let Some(first) = r.first.take() {
        if !first.is_empty() {
            return Ok(first);
        }
    }
    loop {
        match r.unsealer.next_block()? {
            Some(b) if b.is_empty() => continue,
            Some(b) => return Ok(b),
            None => return Ok(Vec::new()),
        }
    }
}

/// The reading of `handle` let go.
pub fn read_close(handle: &str) {
    if let Some(m) = readings().as_mut() {
        m.remove(handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASS: &str = "une phrase assez longue";

    #[test]
    fn a_file_is_written_beside_its_place_then_opened_into_its_archive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("serveur.escouade-backup");
        let h = open_file_with(&path, PASS, "Coolify", "2.3.0", 1_000).unwrap();
        let bytes: Vec<u8> = (0..(BLOCK * 2 + 9)).map(|i| (i % 13) as u8).collect();
        for c in bytes.chunks(BLOCK / 3) {
            write_file(&h, c).unwrap();
        }
        assert!(part_of(&path).exists() && !path.exists());
        let saved = finish_file(&h, true).unwrap().unwrap();
        assert!(path.exists() && !part_of(&path).exists());
        assert_eq!(saved.bytes, std::fs::metadata(&path).unwrap().len());
        assert!(write_file(&h, b"x").is_err());
        let out = dir.path().join("serveur.tar.gz");
        assert!(unseal_file(&path, &out, "pas la bonne phrase").is_err());
        assert!(!out.exists() && !part_of(&out).exists());
        let opened = unseal_file(&path, &out, PASS).unwrap();
        assert_eq!(opened.bytes, bytes.len() as u64);
        assert_eq!(std::fs::read(&out).unwrap(), bytes);

        // Let go: nothing left.
        let other = dir.path().join("autre.escouade-backup");
        let h = open_file_with(&other, PASS, "s", "v", 1_000).unwrap();
        write_file(&h, b"abc").unwrap();
        assert_eq!(finish_file(&h, false).unwrap(), None);
        assert!(!other.exists() && !part_of(&other).exists());
        assert!(open_file_with(&other, "court", "s", "v", 1_000).is_err());
        assert!(!part_of(&other).exists());
    }

    fn sealed(bytes: &[u8]) -> Vec<u8> {
        let mut s = Sealer::with_rounds(Vec::new(), PASS, "Coolify", "2.3.0", 1_000).unwrap();
        // In uneven parts, as the server's chunks come.
        for part in bytes.chunks(333_333) {
            s.write(part).unwrap();
        }
        s.finish().unwrap()
    }

    fn opened(file: &[u8], pass: &str) -> Result<Vec<u8>> {
        let u = Unsealer::new(file, pass)?;
        let mut out = Vec::new();
        u.copy_to(&mut out)?;
        Ok(out)
    }

    #[test]
    fn a_short_passphrase_is_refused() {
        assert!(Sealer::with_rounds(Vec::new(), "court", "s", "v", 1_000).is_err());
    }

    #[test]
    fn what_is_sealed_opens_with_its_passphrase_alone() {
        for size in [0, 10, BLOCK, BLOCK + 1, 3 * BLOCK + 17] {
            let bytes: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
            let file = sealed(&bytes);
            assert!(file.starts_with(MAGIC.as_bytes()));
            // Nothing of the archive in the clear.
            if size >= 64 {
                assert!(!file.windows(64).any(|w| w == &bytes[..64]));
            }
            assert_eq!(opened(&file, PASS).unwrap(), bytes, "{size}");
            assert!(opened(&file, "une autre phrase longue").is_err());
        }
    }

    #[test]
    fn the_head_says_where_it_comes_from() {
        let file = sealed(b"abc");
        let (head, _) = read_head(&mut file.as_slice()).unwrap();
        assert_eq!(head.server, "Coolify");
        assert_eq!(head.version, "2.3.0");
        assert_eq!(head.content, "tar.gz");
        assert_eq!(head.rounds, 1_000);
        assert!(read_head(&mut &b"autre chose\n{}\n"[..]).is_err());
    }

    #[test]
    fn a_file_cut_changed_or_with_its_blocks_moved_opens_nothing() {
        let bytes: Vec<u8> = (0..(2 * BLOCK + 5)).map(|i| (i % 7) as u8).collect();
        let file = sealed(&bytes);
        // Cut after the first block: no last block.
        let head_len = file
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'\n')
            .nth(1)
            .unwrap()
            .0
            + 1;
        let first = head_len + 4 + BLOCK + TAG;
        assert!(opened(&file[..first], PASS).is_err());
        // A byte changed.
        let mut changed = file.clone();
        changed[first - 3] ^= 1;
        assert!(opened(&changed, PASS).is_err());
        // The head changed.
        let mut head = file.clone();
        let at = head.windows(7).position(|w| w == b"Coolify").unwrap();
        head[at] = b'K';
        assert!(opened(&head, PASS).is_err());
        // Two blocks swapped.
        let second = first + 4 + BLOCK + TAG;
        let mut swapped = file[..head_len].to_vec();
        swapped.extend_from_slice(&file[first..second]);
        swapped.extend_from_slice(&file[head_len..first]);
        swapped.extend_from_slice(&file[second..]);
        assert!(opened(&swapped, PASS).is_err());
        // Bytes after the last block.
        let mut longer = file.clone();
        longer.push(0);
        assert!(opened(&longer, PASS).is_err());
    }

    #[test]
    fn a_backup_read_by_blocks_for_a_restoration_ends_only_at_its_last_block() {
        let dir = tempfile::tempdir().unwrap();
        let bytes: Vec<u8> = (0..(2 * BLOCK + 5)).map(|i| (i % 11) as u8).collect();
        let file = sealed(&bytes);
        let path = dir.path().join("s.escouade-backup");
        std::fs::write(&path, &file).unwrap();
        assert!(read_open(&path, "pas la bonne phrase").is_err());
        let r = read_open(&path, PASS).unwrap();
        assert_eq!(
            (r.server.as_str(), r.version.as_str()),
            ("Coolify", "2.3.0")
        );
        assert_eq!(r.size, file.len() as u64);
        let mut got = Vec::new();
        loop {
            let b = read_next(&r.handle).unwrap();
            if b.is_empty() {
                break;
            }
            got.extend(b);
        }
        assert_eq!(got, bytes);
        read_close(&r.handle);
        assert!(read_next(&r.handle).is_err());

        // Cut after its first block: an error, never an end.
        let head_len = file
            .iter()
            .enumerate()
            .filter(|(_, b)| **b == b'\n')
            .nth(1)
            .unwrap()
            .0
            + 1;
        std::fs::write(&path, &file[..head_len + 4 + BLOCK + TAG]).unwrap();
        let r = read_open(&path, PASS).unwrap();
        assert_eq!(read_next(&r.handle).unwrap().len(), BLOCK);
        assert!(read_next(&r.handle).is_err());
        read_close(&r.handle);
    }
}
