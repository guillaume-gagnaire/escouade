//! The fingerprint of a certificate (§4.5): the SHA-256 of its public key (SPKI), so that it outlives the certificate
//! that carries the key. Shown in base32, by groups of four; its first 80 bits (16 characters) go into the codes.

use std::fmt;

use data_encoding::BASE32_NOPAD;
use sha2::{Digest, Sha256};

use crate::CertError;

/// The bytes of the short form: 80 bits, 16 characters of base32.
pub const SHORT_BYTES: usize = 10;

/// The SHA-256 of a certificate's public key (its SPKI, DER).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    /// The fingerprint of a public key (its SPKI, DER).
    pub fn of_spki(spki: &[u8]) -> Self {
        Fingerprint(Sha256::digest(spki).into())
    }

    /// The fingerprint of a certificate (DER): the SHA-256 of its public key.
    pub fn of_cert(cert: &[u8]) -> Result<Self, CertError> {
        let (_, parsed) =
            x509_parser::parse_x509_certificate(cert).map_err(|_| CertError::Unreadable)?;
        Ok(Self::of_spki(parsed.public_key().raw))
    }

    /// As the screen and the log show it: base32, by groups of four (`AB3D-EF5G-…`, 13 groups).
    pub fn display(&self) -> String {
        grouped(&BASE32_NOPAD.encode(&self.0))
    }

    /// The short form that goes into a code: the first 80 bits, in base32 by groups of four (`AB3D-EF5G-HJ6K-MN7P`).
    pub fn short(&self) -> String {
        grouped(&BASE32_NOPAD.encode(&self.0[..SHORT_BYTES]))
    }

    /// The short form's bytes.
    pub fn short_bytes(&self) -> [u8; SHORT_BYTES] {
        let mut out = [0; SHORT_BYTES];
        out.copy_from_slice(&self.0[..SHORT_BYTES]);
        out
    }

    /// In JSON: 64 lower-case hexadecimal digits.
    pub fn hex(&self) -> String {
        hex::encode(self.0)
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let bytes = hex::decode(text.trim()).ok()?;
        Some(Fingerprint(bytes.try_into().ok()?))
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({})", self.display())
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.display())
    }
}

impl serde::Serialize for Fingerprint {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.hex())
    }
}

impl<'de> serde::Deserialize<'de> for Fingerprint {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Fingerprint::from_hex(&text).ok_or_else(|| serde::de::Error::custom("a fingerprint"))
    }
}

fn grouped(text: &str) -> String {
    text.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// A fingerprint pasted or read from a code: whole (from the log, the screen) or short (from a code, a QR).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pasted {
    Whole(Fingerprint),
    Short([u8; SHORT_BYTES]),
}

impl Pasted {
    /// What was pasted, its separators, spaces and case aside; None when it is neither form (a character out of
    /// base32, a length of neither, trailing bits that are not zero).
    pub fn parse(text: &str) -> Option<Self> {
        let clean: String = text
            .chars()
            .filter(|c| !matches!(c, '-' | ' ' | '\t' | '\n' | '\r' | ':' | '.'))
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let bytes = BASE32_NOPAD.decode(clean.as_bytes()).ok()?;
        match bytes.len() {
            32 => Some(Pasted::Whole(Fingerprint(bytes.try_into().ok()?))),
            SHORT_BYTES => Some(Pasted::Short(bytes.try_into().ok()?)),
            _ => None,
        }
    }

    /// The certificate presented has this fingerprint: all of it, or its first 80 bits.
    pub fn matches(&self, presented: &Fingerprint) -> bool {
        match self {
            Pasted::Whole(f) => f == presented,
            Pasted::Short(s) => s == &presented.short_bytes(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shown_whole_and_short_read_back() {
        let f = Fingerprint::of_spki(b"a key");
        let whole = f.display();
        assert_eq!(whole.len(), 52 + 12);
        assert_eq!(Pasted::parse(&whole), Some(Pasted::Whole(f)));
        assert_eq!(Pasted::parse(&whole.to_lowercase()), Some(Pasted::Whole(f)));
        let short = f.short();
        assert_eq!(short.len(), 16 + 3);
        assert!(Pasted::parse(&short).unwrap().matches(&f));
        assert!(!Pasted::parse(&short)
            .unwrap()
            .matches(&Fingerprint::of_spki(b"another key")));
        assert_eq!(Pasted::parse("not base32 at all!"), None);
        assert_eq!(Pasted::parse("ABCD"), None);
        assert_eq!(Fingerprint::from_hex(&f.hex()), Some(f));
    }
}
