//! Project #7's steps (docs/riscv-computer.md, "The steps"), each as the claims it is to show, each
//! claim with its referents. It is `riscv-computer/steps.toml`:
//!
//! ```toml
//! [[step]]
//! step = 0                 # 0, 1, 2, … in order
//! closed = true            # only when no claim of it is `unknown`
//! shows = "..."            # what the step shows, in a line
//!
//! [[step.claim]]           # a claim, as a part's or a build's is written ([`Claim`])
//! id = "fp-faults"
//! says = "..."
//! test = "xtask step0_boots_and_the_fp_probe_is_stopped"
//! ```
//!
//! A claim's grade comes from its referents, as on a part or a build: `proof`, `check` and `test`
//! give proven, checked and tested, `record` measured and `trusted` trusted. A claim with none is
//! `unknown`. So a step that is not closed lists what it is still to show, and closing it is a
//! change to this file that a test holds: every claim of a closed step has a referent, and the steps
//! before a closed one are closed. That each `test`, `check` or `proof` names code that exists is
//! held in crates/repo (`a_code_referent_names_code_that_exists`), and each `trusted` and `record`
//! by [`crate::Catalogue::with_steps`].
//!
//! The dock's stages (docs/machine-dock.md, "The stages") are kept the same way, in
//! `riscv-computer/dock.toml`, as `[[stage]]` with `stage = 1` first and their claims as
//! `[[stage.claim]]`. A stage that is not begun is not there.

use crate::{Claim, Source, check_claims, read_source};
use serde::Deserialize;
use std::path::Path;

/// Where the steps live, relative to the repo root.
pub const STEPS: &str = "riscv-computer/steps.toml";

/// Where the dock's stages live, relative to the repo root.
pub const DOCK: &str = "riscv-computer/dock.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    step: Vec<Step>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dock {
    stage: Vec<Step>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// Its number: a step's, or a stage's of the dock.
    #[serde(alias = "stage")]
    pub step: u32,
    pub closed: bool,
    pub shows: String,
    #[serde(default)]
    pub claim: Vec<Claim>,
}

pub fn read(root: &Path) -> Result<Source, String> {
    read_source(root, &root.join(STEPS))
}

pub fn read_dock(root: &Path) -> Result<Source, String> {
    read_source(root, &root.join(DOCK))
}

/// Reads the steps, refusing them out of order, a step with no claim or nothing it shows, claims
/// out of shape ([`check_claims`]), a closed step with an `unknown` claim, and a closed step after
/// an open one.
pub fn parse(file: &Source) -> Result<Vec<Step>, String> {
    let File { step } = toml::from_str(&file.text).map_err(|e| format!("{}: {e}", file.path))?;
    checked(file, "step", 0, step)
}

/// Reads the dock's stages, refusing what [`parse`] refuses of steps, but that they begin at 1.
pub fn parse_dock(file: &Source) -> Result<Vec<Step>, String> {
    let Dock { stage } = toml::from_str(&file.text).map_err(|e| format!("{}: {e}", file.path))?;
    checked(file, "stage", 1, stage)
}

fn checked(file: &Source, what: &str, first: u32, steps: Vec<Step>) -> Result<Vec<Step>, String> {
    for (i, (s, number)) in steps.iter().zip(first..).enumerate() {
        let at = format!("{}: {what} {}", file.path, s.step);
        if s.step != number {
            return Err(format!(
                "{at}: {what}s go {first}, {}, … in order",
                first + 1
            ));
        }
        if s.shows.trim().is_empty() || s.claim.is_empty() {
            return Err(format!("{at}: says what it shows, with claims"));
        }
        check_claims(&at, &s.claim)?;
        if s.closed {
            if let Some(c) = s.claim.iter().find(|c| c.referents().next().is_none()) {
                return Err(format!(
                    "{at}: closed, but claim {} is unknown: it has no referent",
                    c.id
                ));
            }
            if i > 0 && !steps[i - 1].closed {
                return Err(format!("{at}: closed after an open {what}"));
            }
        }
    }
    Ok(steps)
}
