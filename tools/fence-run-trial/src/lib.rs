//! Le lanceur d'essai de WB-1 (ESC-705), jamais branché à Escouade : voir `README.md` et
//! `docs/WINDOWS-ISOLATION.md` § 3, « La porte ».
//!
//! - [`token`] dérive le jeton B2 de la maquette : restreint (le SID de l'utilisateur, sa session, les groupes
//!   ordinaires et le SID d'un ensemble `S-1-9-…`), en faible intégrité, avec un DACL par défaut à lui ;
//! - [`launch`] lance une commande sous ce jeton par `CreateProcessAsUser`, ses poignées et sa console héritées,
//!   tout son arbre tenu par un Job, et rend son code de sortie ;
//! - [`acl`] pose et lit les ACE de refus et les étiquettes « bas » ;
//! - [`project`] crée le projet d'essai dans un dossier temporaire, et le défait en le vérifiant ;
//! - [`probe`] : les sondes que le binaire lance sous le jeton (ouvrir un processus, le presse-papiers).
//!
//! Tout est Windows seulement : ailleurs la crate est vide et le binaire le dit.

#[cfg(windows)]
pub mod acl;
#[cfg(windows)]
pub mod launch;
#[cfg(windows)]
pub mod probe;
#[cfg(windows)]
pub mod project;
#[cfg(windows)]
pub mod sid;
#[cfg(windows)]
pub mod token;
#[cfg(windows)]
mod wide;
