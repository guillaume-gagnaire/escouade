//! The administrators' chain (ESC-907, `docs/TEAM-MULTI.md` §7.6): what proves that an administrator of the team was
//! named by an administrator in place, and so on back to the founder, whose key the genesis names for good.
//!
//! The fingerprint of a team says which team one speaks of; it proves nothing of who lets a newcomer in. A signature
//! does. So each change of the administrators is signed, by the leaf of the administrator who makes the commit:
//!
//! - a [`Link`] names one key: a device's, made an administrator's; the recovery key's; or the end of one of them. Its
//!   signature covers the team's fingerprint and the digest of every link before it: it leaves neither its team nor
//!   its place;
//! - the [`AdminChain`] is their register, in the team's roster: every member holds the same one, and the Welcome
//!   brings it. It only grows. Replayed from the founder's key ([`AdminChain::in_place`]), it gives the keys **in
//!   place**, and `policy.rs` refuses a commit after which they are not exactly those of the administrators' devices
//!   and of the recovery key ([`rooted`]);
//! - the card of the team code carries the [`Origin`] of its author: the genesis, the links that lead from the founder
//!   to the leaf that signs it, and the length and the head of the register. The newcomer checks it before it asks,
//!   then checks the group its Welcome brings against it.
//!
//! **The recovery key** is named as the administrators' devices are, by the signature key its 24 words give. Not by its
//! anchor (`anchor.rs`), which each administrator's device keeps, those of the administrators who left included.
//!
//! **What it does not say**: an absence. A newcomer who is shown an older state of the team sees a chain that was good
//! then; the card's date and a new code when an administrator leaves are what bound it (§7.2).

use std::collections::BTreeMap;

use base64::engine::general_purpose::STANDARD_NO_PAD;
use base64::Engine as _;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sha2::{Digest, Sha256};

use crate::content::verify_ed25519;
use crate::identity::{DeviceKind, Identity, MemberId};
use crate::roster::{Genesis, Role, Roster, TeamFingerprint};
use crate::Error;

const CHAIN_LABEL: &[u8] = b"escouade/admin-chain/v1\0";
const LINK_LABEL: &[u8] = b"escouade/admin-link/v1\0";

/// A link without its signature: what it does, the member, the key, the epoch, who signs.
const UNSIGNED: usize = 1 + 16 + 32 + 8 + 32;
const LINK: usize = UNSIGNED + 64;

/// What a link does to the key it names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    /// A member's device is an administrator's.
    Device,
    /// The team's recovery key is an administrator.
    Recovery,
    /// The key is no longer an administrator's.
    End,
}

/// One signature of an administrator in place, on one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    /// Whose device it is; zeros for the recovery key, which is no member's.
    pub member: MemberId,
    /// The key named: a leaf's signature key.
    pub key: [u8; 32],
    /// The epoch of the group the commit applied to.
    pub epoch: u64,
    /// The signature key of the administrator who signs.
    pub by: [u8; 32],
    pub signature: [u8; 64],
}

impl Link {
    fn unsigned(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(LINK);
        out.push(match self.kind {
            LinkKind::Device => 1,
            LinkKind::Recovery => 2,
            LinkKind::End => 3,
        });
        out.extend_from_slice(&self.member.0);
        out.extend_from_slice(&self.key);
        out.extend_from_slice(&self.epoch.to_be_bytes());
        out.extend_from_slice(&self.by);
        out
    }

    fn to_bytes(&self) -> Vec<u8> {
        let mut out = self.unsigned();
        out.extend_from_slice(&self.signature);
        out
    }

    fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let bytes: &[u8; LINK] = bytes
            .try_into()
            .map_err(|_| Error::Encoding("a link of the administrators' chain".into()))?;
        fn part<const N: usize>(bytes: &[u8; LINK], at: usize) -> [u8; N] {
            bytes[at..at + N].try_into().expect("inside the link")
        }
        Ok(Self {
            kind: match bytes[0] {
                1 => LinkKind::Device,
                2 => LinkKind::Recovery,
                3 => LinkKind::End,
                _ => return Err(Error::Encoding("what a link does".into())),
            },
            member: MemberId(part(bytes, 1)),
            key: part(bytes, 17),
            epoch: u64::from_be_bytes(part(bytes, 49)),
            by: part(bytes, 57),
            signature: part(bytes, UNSIGNED),
        })
    }

    /// What its signature covers: the team, everything signed before it, and itself.
    fn signed(&self, team: &TeamFingerprint, before: &[u8; 32]) -> Vec<u8> {
        let mut out = LINK_LABEL.to_vec();
        out.extend_from_slice(&team.0);
        out.extend_from_slice(before);
        out.extend_from_slice(&self.unsigned());
        out
    }

    fn verify(&self, team: &TeamFingerprint, before: &[u8; 32]) -> Result<(), Error> {
        verify_ed25519(&self.by, &self.signed(team, before), &self.signature)
            .map_err(|_| Error::Unrooted)
    }
}

fn to_text<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&STANDARD_NO_PAD.encode(bytes))
}

fn from_text<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
    STANDARD_NO_PAD
        .decode(String::deserialize(d)?)
        .map_err(serde::de::Error::custom)
}

// One base 64 text each: the roster is in every epoch's group context, the card has 8 KiB.
impl Serialize for Link {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        to_text(&self.to_bytes(), s)
    }
}

impl<'de> Deserialize<'de> for Link {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Link::from_bytes(&from_text(d)?).map_err(serde::de::Error::custom)
    }
}

/// Whose a key in place is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holder {
    Device(MemberId),
    Recovery,
}

/// The keys of the team's administrators, at the end of a chain.
pub type InPlace = BTreeMap<[u8; 32], Holder>;

/// A signature key, as the chain holds it.
pub(crate) fn key32(key: &[u8]) -> Result<[u8; 32], Error> {
    key.try_into().map_err(|_| Error::Unrooted)
}

/// The register of every link of a team, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AdminChain(Vec<Link>);

impl AdminChain {
    pub fn links(&self) -> &[Link] {
        &self.0
    }

    /// The digest of the team and of the first `links` links; None when the chain is shorter.
    pub fn head_at(&self, team: &TeamFingerprint, links: usize) -> Option<[u8; 32]> {
        let links = self.0.get(..links)?;
        Some(links.iter().fold(start(team), |head, l| after(&head, l)))
    }

    /// Adds a link signed by `sign`, the administrator in place whose key is `by`.
    pub(crate) fn push(
        &mut self,
        team: &TeamFingerprint,
        (kind, member, key): (LinkKind, MemberId, [u8; 32]),
        epoch: u64,
        by: [u8; 32],
        sign: impl FnOnce(&[u8]) -> Result<Vec<u8>, Error>,
    ) -> Result<(), Error> {
        let mut link = Link {
            kind,
            member,
            key,
            epoch,
            by,
            signature: [0; 64],
        };
        let before = self
            .head_at(team, self.0.len())
            .expect("the whole chain has a head");
        link.signature = sign(&link.signed(team, &before))?
            .try_into()
            .map_err(|_| Error::Encoding("an Ed25519 signature is 64 bytes".into()))?;
        self.0.push(link);
        Ok(())
    }

    /// The chain replayed from the founder's key: each link signed by a key in place at that point, naming one that was
    /// not (or ending one that was). The first `checked` links' signatures are not verified again: those of a chain
    /// this device already holds. Gives the keys in place at the end.
    pub fn in_place(
        &self,
        team: &TeamFingerprint,
        genesis: &Genesis,
        checked: usize,
    ) -> Result<InPlace, Error> {
        let mut keys = InPlace::new();
        keys.insert(key32(&genesis.owner_key)?, Holder::Device(genesis.owner));
        let mut head = start(team);
        let mut epoch = 0;
        for (i, link) in self.0.iter().enumerate() {
            if !keys.contains_key(&link.by) || link.epoch < epoch {
                return Err(Error::Unrooted);
            }
            if i >= checked {
                link.verify(team, &head)?;
            }
            let held = match link.kind {
                LinkKind::Device => Holder::Device(link.member),
                LinkKind::Recovery => Holder::Recovery,
                LinkKind::End => {
                    keys.remove(&link.key).ok_or(Error::Unrooted)?;
                    head = after(&head, link);
                    epoch = link.epoch;
                    continue;
                }
            };
            if keys.insert(link.key, held).is_some() {
                return Err(Error::Unrooted);
            }
            head = after(&head, link);
            epoch = link.epoch;
        }
        Ok(keys)
    }

    /// The links that lead from the founder to `key`, the last one that named it: none for the founder's own.
    fn lineage(&self, team: &TeamFingerprint, key: &[u8; 32]) -> Vec<Step> {
        // The link that named each key, as it was when that link was signed.
        let mut named: BTreeMap<[u8; 32], usize> = BTreeMap::new();
        let mut parent = Vec::with_capacity(self.0.len());
        let mut heads = Vec::with_capacity(self.0.len());
        let mut head = start(team);
        for (i, link) in self.0.iter().enumerate() {
            parent.push(named.get(&link.by).copied());
            heads.push(head);
            head = after(&head, link);
            if link.kind != LinkKind::End {
                named.insert(link.key, i);
            }
        }
        let mut steps = Vec::new();
        let mut at = named.get(key).copied();
        while let Some(i) = at {
            steps.push(Step {
                before: heads[i],
                link: self.0[i].clone(),
            });
            at = parent[i];
        }
        steps.reverse();
        steps
    }

    /// The origin a card signed by `author` carries.
    pub fn origin(
        &self,
        group_id: &[u8],
        genesis: &Genesis,
        author: &[u8],
    ) -> Result<Origin, Error> {
        let team = TeamFingerprint::of(group_id, genesis);
        let head = self
            .head_at(&team, self.0.len())
            .expect("the whole chain has a head");
        Ok(Origin {
            genesis: genesis.clone(),
            lineage: self.lineage(&team, &key32(author)?),
            links: self.0.len() as u32,
            head,
        })
    }
}

fn start(team: &TeamFingerprint) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(CHAIN_LABEL);
    h.update(team.0);
    h.finalize().into()
}

fn after(head: &[u8; 32], link: &Link) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(CHAIN_LABEL);
    h.update(head);
    h.update(link.to_bytes());
    h.finalize().into()
}

/// A link taken out of its chain, with the digest of what came before it (its signature covers it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    pub before: [u8; 32],
    pub link: Link,
}

impl Serialize for Step {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        to_text(&[&self.before[..], &self.link.to_bytes()].concat(), s)
    }
}

impl<'de> Deserialize<'de> for Step {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let bytes = from_text(d)?;
        let (before, link) = bytes
            .split_at_checked(32)
            .ok_or_else(|| serde::de::Error::custom("a step of a lineage"))?;
        Ok(Step {
            before: before.try_into().expect("32 bytes"),
            link: Link::from_bytes(link).map_err(serde::de::Error::custom)?,
        })
    }
}

/// Where the author of a card comes from, back to the founder.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Origin {
    pub genesis: Genesis,
    /// The links from the founder to the author, the founder's own first.
    pub lineage: Vec<Step>,
    /// The length of the team's chain when the card was made, and its head: the chain of the group entered goes
    /// through them.
    pub links: u32,
    #[serde(with = "hex::serde")]
    pub head: [u8; 32],
}

impl Origin {
    /// The key this origin leads to, every signature checked from the founder's key on.
    pub fn author(&self, team: &TeamFingerprint) -> Result<[u8; 32], Error> {
        let mut key = key32(&self.genesis.owner_key)?;
        let mut epoch = 0;
        for step in &self.lineage {
            let link = &step.link;
            if link.kind == LinkKind::End || link.by != key || link.epoch < epoch {
                return Err(Error::Unrooted);
            }
            link.verify(team, &step.before)?;
            (key, epoch) = (link.key, link.epoch);
        }
        Ok(key)
    }
}

/// The keys of the administrators of a group: each device of an administrator of `roster` among `leaves`, and its
/// recovery key. Those its chain must leave in place, no more and no less.
pub(crate) fn administrators<'a>(
    roster: &Roster,
    leaves: impl Iterator<Item = (Identity, &'a [u8])>,
) -> Result<InPlace, Error> {
    let mut keys = InPlace::new();
    keys.insert(key32(&roster.recovery.signature_key)?, Holder::Recovery);
    for (who, key) in leaves {
        if who.kind == DeviceKind::Device && roster.role(&who.member) == Some(Role::Admin) {
            keys.insert(key32(key)?, Holder::Device(who.member));
        }
    }
    Ok(keys)
}

/// The keys in place in a group, its administrators named back to the founder of `team`: refused when its chain does
/// not hold, or does not name them exactly. The first `checked` links' signatures are not verified again.
pub(crate) fn rooted<'a>(
    chain: &AdminChain,
    team: &TeamFingerprint,
    roster: &Roster,
    leaves: impl Iterator<Item = (Identity, &'a [u8])>,
    checked: usize,
) -> Result<InPlace, Error> {
    let keys = chain.in_place(team, &roster.genesis, checked)?;
    if keys != administrators(roster, leaves)? {
        return Err(Error::Unrooted);
    }
    Ok(keys)
}
