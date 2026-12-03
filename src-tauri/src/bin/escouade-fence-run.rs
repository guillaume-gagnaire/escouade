//! `escouade-fence-run`: the launcher of the fence of a private project under native Windows (WB-2,
//! docs/WINDOWS-ISOLATION.md § 5.1, crate `escouade-winfence`). It runs a command under a restricted token at low
//! integrity, its handles and console inherited, and relays its exit code; a step that fails is a refusal said by an
//! exit code and a line on the standard error, never a launch without the fence. Shipped and signed beside the app;
//! elsewhere than Windows it refuses. Not wired to the app yet (WB-4).

fn main() {
    std::process::exit(escouade_winfence::main());
}
