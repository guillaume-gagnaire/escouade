//! The launcher's refusals: one exit code per step, and one line on the standard error that Escouade reads and shows.
//!
//! A refusal is always said, never worked around: no step falls back to a launch without the fence. The command is
//! never started before every step that builds the fence has passed (`launch::run`), so a refusal means nothing ran.

use std::fmt;

/// What every refusal's line starts with, on the standard error.
pub const PREFIX: &str = "escouade-fence-run : la barrière n'a pas pu être posée";

/// The first of the launcher's own exit codes; a step's code is `BASE + its number`. A command may exit with one of
/// them too: the line on the standard error, which starts with [`PREFIX`], is what tells a refusal for sure.
pub const BASE: u32 = 0xE5CF_0000;

/// The step that refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The arguments: `--config <file> -- <program> [arguments…]`.
    Usage,
    /// Not under Windows: the fence is Windows's.
    NotWindows,
    /// The launcher already runs under a fence (a restricted token, or below medium integrity).
    AlreadyFenced,
    /// The configuration file: missing, unreadable, malformed, or SIDs that are not those it must hold.
    Config,
    /// The configuration file can be written, replaced or have its rights changed under the fence.
    ConfigWritable,
    /// `CreateRestrictedToken`.
    Restrict,
    /// The token's default DACL.
    DefaultDacl,
    /// The token's low integrity level.
    Integrity,
    /// The derived token, read back, is not the fence it must be.
    Verify,
    /// The program: not found, or an argument a batch file cannot be given safely.
    Program,
    /// The Job that holds the command's tree.
    Job,
    /// `CreateProcessAsUser`.
    Launch,
}

impl Step {
    /// Every step, in order.
    pub const ALL: [Step; 12] = [
        Step::Usage,
        Step::NotWindows,
        Step::AlreadyFenced,
        Step::Config,
        Step::ConfigWritable,
        Step::Restrict,
        Step::DefaultDacl,
        Step::Integrity,
        Step::Verify,
        Step::Program,
        Step::Job,
        Step::Launch,
    ];

    /// The launcher's exit code for this step.
    pub fn code(self) -> u32 {
        BASE + 1 + Step::ALL.iter().position(|s| *s == self).unwrap_or(0) as u32
    }

    /// The step an exit code says, if it is one of the launcher's.
    pub fn of_code(code: u32) -> Option<Step> {
        Step::ALL.into_iter().find(|s| s.code() == code)
    }

    /// Its short name, in the refusal's line.
    pub fn label(self) -> &'static str {
        match self {
            Step::Usage => "arguments",
            Step::NotWindows => "système",
            Step::AlreadyFenced => "déjà sous une barrière",
            Step::Config => "configuration",
            Step::ConfigWritable => "configuration modifiable",
            Step::Restrict => "jeton restreint",
            Step::DefaultDacl => "DACL par défaut",
            Step::Integrity => "faible intégrité",
            Step::Verify => "vérification du jeton",
            Step::Program => "programme",
            Step::Job => "Job",
            Step::Launch => "lancement",
        }
    }
}

/// A refusal: its step and what went wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub step: Step,
    pub detail: String,
}

impl Refusal {
    pub fn new(step: Step, detail: impl Into<String>) -> Refusal {
        Refusal {
            step,
            detail: detail.into(),
        }
    }

    /// Says it on the standard error, and gives the exit code.
    pub fn report(&self) -> i32 {
        eprintln!("{self}");
        self.step.code() as i32
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{PREFIX} ({}) : {}", self.step.label(), self.detail)
    }
}

impl std::error::Error for Refusal {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_has_its_own_code_and_reads_back() {
        let mut codes: Vec<u32> = Step::ALL.iter().map(|s| s.code()).collect();
        for s in Step::ALL {
            assert_eq!(Step::of_code(s.code()), Some(s));
        }
        codes.dedup();
        assert_eq!(codes.len(), Step::ALL.len());
        assert_eq!(Step::of_code(0), None);
        assert_eq!(Step::of_code(7), None);
    }

    #[test]
    fn the_line_says_the_step_and_the_reason() {
        let r = Refusal::new(
            Step::Restrict,
            "CreateRestrictedToken : Paramètre incorrect",
        );
        assert_eq!(
            r.to_string(),
            "escouade-fence-run : la barrière n'a pas pu être posée (jeton restreint) : CreateRestrictedToken : \
             Paramètre incorrect"
        );
    }
}
