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

use crate::{Claim, Source, check_claims, read_source};
use serde::Deserialize;
use std::path::Path;

/// Where the steps live, relative to the repo root.
pub const STEPS: &str = "riscv-computer/steps.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    step: Vec<Step>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub step: u32,
    pub closed: bool,
    pub shows: String,
    #[serde(default)]
    pub claim: Vec<Claim>,
}

pub fn read(root: &Path) -> Result<Source, String> {
    read_source(root, &root.join(STEPS))
}

/// Reads the steps, refusing them out of order, a step with no claim or nothing it shows, claims
/// out of shape ([`check_claims`]), a closed step with an `unknown` claim, and a closed step after
/// an open one.
pub fn parse(file: &Source) -> Result<Vec<Step>, String> {
    let File { step: steps } =
        toml::from_str(&file.text).map_err(|e| format!("{}: {e}", file.path))?;
    for (i, s) in steps.iter().enumerate() {
        let at = format!("{}: step {}", file.path, s.step);
        if usize::try_from(s.step).ok() != Some(i) {
            return Err(format!("{at}: steps go 0, 1, 2, … in order"));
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
                return Err(format!("{at}: closed after an open step"));
            }
        }
    }
    Ok(steps)
}
