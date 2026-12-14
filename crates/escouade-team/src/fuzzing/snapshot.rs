//! A project's snapshot (TS-5) as it comes from the server and from a member: the bytes as a snapshot (its encoding
//! goes back and forth), as the state of a snapshot (refused, or the one its devices signed, loaded whole), and a snapshot sealed by the fixture's device, changed by the bytes: it opens as the one
//! sealed, or not at all.

use escouade_team_crypto::ops::{Sealed, Snapshot};

use super::{alter, sealed_snapshot, PROJECT};
use crate::replica::{Replica, SignedState};
use crate::wire;

pub fn snapshot(data: &[u8]) {
    if let Ok(s) = Snapshot::from_bytes(data) {
        assert_eq!(Snapshot::from_bytes(&s.to_bytes()).expect("again"), s);
    }
    let (record, sealed, plain) = sealed_snapshot();
    if let Ok(state) = SignedState::from_bytes(data) {
        let again = SignedState::from_bytes(&state.to_bytes().expect("its bytes"));
        assert_eq!(again.expect("what was read reads again"), state);
        // Only the fixture's operation is signed by a leaf of the team: no other state opens.
        let real = Snapshot::from_bytes(plain).expect("the fixture");
        let checked = state.checked(&real.chains, |op| Ok(op.open(record, &PROJECT)?));
        if let Ok(checked) = checked {
            let whole = SignedState::from_bytes(&real.state).expect("the fixture");
            assert_eq!(state, whole, "a state changed opens as another");
            let copy = Replica::in_memory().expect("a copy");
            copy.load_snapshot(&checked, real.upto).expect("loaded");
            assert_eq!(copy.state().expect("its state"), checked);
        }
    }
    if let Ok(s) = wire::decode::<Sealed>(&alter(sealed, data)) {
        if let Ok(snap) = s.open_snapshot(record, &PROJECT) {
            assert_eq!(
                snap.to_bytes(),
                *plain,
                "a snapshot changed opens as another"
            );
        }
    }
    if let Ok(s) = wire::decode::<Sealed>(data) {
        let _ = s.open_snapshot(record, &PROJECT);
    }
}
