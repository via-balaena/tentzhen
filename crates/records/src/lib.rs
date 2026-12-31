//! The catalogue's records: parts and versioned builds, parsed from `parts/` and `builds/` and
//! checked against the contract every consumer relies on (the site, the warehouse). Both can carry
//! claims, in one shape: [`Claim`]. A claim assumed rather than shown names an entry in the trusted
//! base, `trusted-base.toml`: [`Trusted`]. The lab log, every hardware action, is [`log`], and a
//! claim's `record` names a measurement record: [`measurement`]. The boards an agent may flash are
//! the lab-target list: [`target`]. Where the lab buys what its builds need, and how far each thing
//! has got, is [`sourcing`]. Hacker Fab's stack beside the industry's, for the fab page, is [`fab`].

pub mod fab;
pub mod log;
pub mod measurement;
pub mod sourcing;
pub mod steps;
pub mod target;

use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub part: String,
    pub kind: Kind,
    pub is: String,
    #[serde(default)]
    pub authorized_only: bool,
    pub datasheet: Option<String>,
    #[serde(default)]
    pub claim: Vec<Claim>,
    /// The file this came from, relative to the repo root. Set on load, never written in a record.
    #[serde(skip)]
    pub record: String,
}

/// What a part is at its lowest level. Commodities (wire, solder) are not parts: a build names
/// them by their properties on the line itself.
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Chip,
    Module,
    Product,
}

/// What kind of thing a line buys, by the letter a schematic labels it with (R4, C3, U15). The
/// letters are the ones Wikipedia's "Reference designator" lists (revision 1367154339, read
/// 2026-10-02), which says its list "does not necessarily comply with standards"; the standards it
/// names, IEEE 315-1975 and ASME Y14.44-2008, are unread. One thing has one class in every build
/// that writes it. A new letter is a variant here and a value in the warehouse's check on a line's
/// class (`crates/warehouse/schema.sql`).
#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    #[serde(rename = "A")]
    Assembly,
    #[serde(rename = "C")]
    Capacitor,
    #[serde(rename = "F")]
    Fuse,
    #[serde(rename = "J")]
    Connector,
    #[serde(rename = "MP")]
    Mechanical,
    #[serde(rename = "PS")]
    PowerSupply,
    #[serde(rename = "Q")]
    Transistor,
    #[serde(rename = "R")]
    Resistor,
    #[serde(rename = "S")]
    Switch,
    #[serde(rename = "U")]
    IntegratedCircuit,
    #[serde(rename = "W")]
    Wire,
    #[serde(rename = "XF")]
    FuseHolder,
}

impl Class {
    pub const ALL: [Class; 12] = [
        Class::Assembly,
        Class::Capacitor,
        Class::Fuse,
        Class::Connector,
        Class::Mechanical,
        Class::PowerSupply,
        Class::Transistor,
        Class::Resistor,
        Class::Switch,
        Class::IntegratedCircuit,
        Class::Wire,
        Class::FuseHolder,
    ];

    /// The letter, as a build writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Class::Assembly => "A",
            Class::Capacitor => "C",
            Class::Fuse => "F",
            Class::Connector => "J",
            Class::Mechanical => "MP",
            Class::PowerSupply => "PS",
            Class::Transistor => "Q",
            Class::Resistor => "R",
            Class::Switch => "S",
            Class::IntegratedCircuit => "U",
            Class::Wire => "W",
            Class::FuseHolder => "XF",
        }
    }

    /// What the letter stands for, in words.
    pub fn means(self) -> &'static str {
        match self {
            Class::Assembly => "assembly: a board or module",
            Class::Capacitor => "capacitor",
            Class::Fuse => "fuse",
            Class::Connector => "connector",
            Class::Mechanical => "mechanical part",
            Class::PowerSupply => "power supply",
            Class::Transistor => "transistor",
            Class::Resistor => "resistor",
            Class::Switch => "switch",
            Class::IntegratedCircuit => "integrated circuit",
            Class::Wire => "wire or cable",
            Class::FuseHolder => "fuse holder",
        }
    }
}

#[derive(Debug, Deserialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Draft,
    Published,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Build {
    pub build: String,
    pub version: u32,
    pub status: Status,
    pub does: String,
    /// Why no board of this build, or of a build that uses it, may be a lab target: the lab-target
    /// list refuses one ([`target`]).
    pub never_a_lab_target: Option<String>,
    /// What changed from the previous version. Required from v2 on.
    pub changes: Option<String>,
    pub drawing: Option<String>,
    #[serde(default)]
    pub line: Vec<Line>,
    #[serde(default)]
    pub uses: Vec<Uses>,
    pub firmware: Option<Firmware>,
    #[serde(default)]
    pub pin: Vec<Pin>,
    #[serde(default)]
    pub step: Vec<Step>,
    #[serde(default)]
    pub claim: Vec<Claim>,
    /// The file this came from, relative to the repo root. Set on load, never written in a record.
    #[serde(skip)]
    pub record: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub part: Option<String>,
    pub commodity: Option<String>,
    pub form: Option<String>,
    pub class: Class,
    pub qty: u32,
}

/// Another build this one is made from, pinned to a version.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Uses {
    pub build: String,
    pub version: u32,
    #[serde(default = "one")]
    pub qty: u32,
}

fn one() -> u32 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Firmware {
    pub name: String,
    pub license: String,
    pub source: String,
    pub release: String,
    pub file: String,
    pub sha256: String,
    pub pin_map: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub name: String,
    pub board_pin: u32,
    pub net: String,
    pub required: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub r#do: String,
    pub run: Option<String>,
    pub expect: Option<String>,
    pub agent: Option<String>,
}

/// A claim on a part or a build version, and its referents. Its grades come from which referents
/// are present, and there is no field to type one: `proof`, `check` and `test` give proven, checked
/// and tested; `record` gives measured, and `trusted` gives trusted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Claim {
    /// Unique in its record. The claim is cited as `<part>#<id>` or `<build>/v<n>#<id>`.
    pub id: String,
    pub says: String,
    /// A proof that shows it (SBY `prove`, Verus), with its tool.
    pub proof: Option<String>,
    /// A bounded check that shows it (SBY `bmc`, Kani), with its bound.
    pub check: Option<String>,
    /// A test that shows it, in simulation or on the host.
    pub test: Option<String>,
    /// The id of the measurement record that shows it on the bench: [`measurement::Measurement`].
    pub record: Option<String>,
    /// The id of the entry in the trusted base that assumes it: [`Trusted`].
    pub trusted: Option<String>,
    /// Numbers the claim states. Each key ends in its unit: [`VALUE_UNITS`].
    #[serde(default)]
    pub values: BTreeMap<String, f64>,
}

/// The unit a claim's value may name, as the last part of its key (`min_volts`, `input_ratio`).
/// `codes` is a raw ADC code, before it is converted. `kelvin` is a temperature or a span of one.
pub const VALUE_UNITS: [&str; 9] = [
    "volts", "amps", "ohms", "watts", "hertz", "seconds", "ratio", "codes", "kelvin",
];

impl Claim {
    /// Its referents by kind, as the warehouse stores them.
    pub fn referents(&self) -> impl Iterator<Item = (&'static str, &str)> {
        [
            ("proof", &self.proof),
            ("check", &self.check),
            ("test", &self.test),
            ("record", &self.record),
            ("trusted", &self.trusted),
        ]
        .into_iter()
        .filter_map(|(kind, r)| r.as_deref().map(|r| (kind, r)))
    }
}

/// Where the trusted base lives, relative to the repo root.
pub const TRUSTED_BASE: &str = "trusted-base.toml";

/// Where the docs live, relative to the repo root: each `.md` there is a page on the site, and each
/// `.svg` in its `img/` a drawing those pages show.
pub const DOCS: &str = "docs";

/// An entry in the trusted base: something assumed, not shown. A claim that rests on it names its
/// `id` as its `trusted` referent, and a `trusted` that names no entry is refused.
///
/// An entry for code of our own that nothing proves lists its files and how many lines of code
/// they hold, which a test recounts from the files (`our_trusted_code_has_the_lines_its_entry_gives`):
/// the size of what is trusted, counted in CI (`docs/riscv-computer.md`, "The proof bar"). Code that
/// isn't ours isn't counted by lines: seL4 counts as one entry ("What carries from baleen"). Code of
/// our own that a proof holds is no entry: it is a [`Proved`].
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trusted {
    pub id: String,
    pub assumes: String,
    /// Our own Rust files this entry is, from the repo root. A file is in one entry at most.
    #[serde(default)]
    pub code: Vec<String>,
    /// How many lines of code the files in `code` hold, by [`lines_of_code`]. Given with `code`.
    pub lines: Option<u32>,
    /// The file this came from, relative to the repo root. Set on load, never written in a record.
    #[serde(skip)]
    pub record: String,
}

/// Code of ours that a proof holds, with the proof's own text: what the trusted base's entries
/// for our code are counted against ("Our unproved code is to be kept smaller than our proved
/// code", `docs/riscv-computer.md`, "What carries from baleen"). It is in the trusted base's file
/// and is no entry of it: nothing rests on it as assumed.
///
/// `code` is files that are built, and every function in them is to carry a contract, which a
/// test holds (`crates/repo`, `a_proved_file_has_no_function_without_a_contract`). `proof` is
/// files that only the prover reads. A contract is the prover's too, and so is each other line
/// of a code file that is for Verus alone, so those lines are counted with the proof and not
/// with the code ([`lines_for_verus`]).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proved {
    pub id: String,
    /// What is proved of the code, in words.
    pub proves: String,
    /// The claim the proof grades `proven`, by its id in project #7's steps or the dock's stages.
    pub claim: String,
    /// The entries the proof rests on: what it is read against, and its tools.
    pub rests_on: Vec<String>,
    /// The Rust files that are proved, from the repo root. A file is listed once in the file.
    pub code: Vec<String>,
    /// How many lines of code they hold: [`lines_of_code`] less [`lines_for_verus`].
    pub lines: u32,
    /// The Rust files that are the proof's own text, from the repo root.
    #[serde(default)]
    pub proof: Vec<String>,
    /// How many lines the proof is: `proof`'s files by [`lines_of_code`], and `code`'s by
    /// [`lines_for_verus`].
    pub proof_lines: u32,
    /// The file this came from, relative to the repo root. Set on load, never written in a record.
    #[serde(skip)]
    pub record: String,
}

/// Code of ours that is built into a system and that nothing rests on: what it asks for is checked
/// by code that is trusted. It is in the trusted base's file so that no file is in a system unseen,
/// and it is in no count.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Untrusted {
    pub id: String,
    /// Why nothing rests on it, and what shows that.
    pub because: String,
    /// Its Rust files, from the repo root. A file is listed once in the file.
    pub code: Vec<String>,
}

/// The count: the lines of our code that nothing proves (every entry's `lines`), of our code
/// that is proved (every [`Proved`]'s `lines`), and of proof (their `proof_lines`). Given in the
/// file, and refused on load unless each is that sum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Count {
    pub unproved: u32,
    pub proved: u32,
    pub proof: u32,
}

/// How many lines of code a Rust file holds, as the trusted base counts them: its lines that,
/// trimmed, are neither empty nor start with `//`, before its first line that is `#[cfg(test)]`.
/// Only what [`tests_come_last`] allows after that line goes uncounted.
pub fn lines_of_code(text: &str) -> u32 {
    let mut lines = 0;
    for line in text.lines().map(str::trim) {
        if line == "#[cfg(test)]" {
            break;
        }
        if !line.is_empty() && !line.starts_with("//") {
            lines += 1;
        }
    }
    lines
}

/// How many of the lines [`lines_of_code`] counts in a Rust file are for Verus alone, in a file
/// that other compilers build too: each attribute that begins `#[cfg_attr(verus_keep_ghost,`,
/// to its end, and each `#[cfg(verus_keep_ghost)]` with the next line of code after it, which it
/// keeps from the other compilers. An attribute ends on its first line when that ends `)]`, and
/// else on the next line that is `))]`, as a contract is written.
pub fn lines_for_verus(text: &str) -> u32 {
    let mut lines = 0;
    let mut inside = false;
    let mut next = false;
    for line in text.lines().map(str::trim) {
        if line == "#[cfg(test)]" {
            break;
        }
        let counted = !line.is_empty() && !line.starts_with("//");
        if inside {
            lines += u32::from(counted);
            inside = line != "))]";
        } else if line.starts_with("#[cfg_attr(verus_keep_ghost,") {
            lines += 1;
            inside = !line.ends_with(")]");
        } else if line == "#[cfg(verus_keep_ghost)]" {
            lines += 1;
            next = true;
        } else if next && counted {
            lines += 1;
            next = false;
        }
    }
    lines
}

/// Whether a Rust file's tests, if it has any, come last, so that [`lines_of_code`] leaves out
/// nothing but them: its first line that is, trimmed, `#[cfg(test)]` starts the line, the next is
/// `mod tests;` or `mod tests {`, and after that module come only blank lines. It reads the module
/// as rustfmt lays it out: its lines indented, its closing brace alone at the start of a line.
pub fn tests_come_last(text: &str) -> bool {
    let mut lines = text.lines().skip_while(|l| l.trim() != "#[cfg(test)]");
    let Some(attribute) = lines.next() else {
        return true;
    };
    let rest: Vec<&str> = lines.collect();
    let blank = |lines: &[&str]| lines.iter().all(|l| l.trim().is_empty());
    attribute == "#[cfg(test)]"
        && match rest.first() {
            Some(&"mod tests;") => blank(&rest[1..]),
            Some(&"mod tests {") => rest.iter().position(|l| *l == "}").is_some_and(|end| {
                rest[1..end]
                    .iter()
                    .all(|l| l.is_empty() || l.starts_with(char::is_whitespace))
                    && blank(&rest[end + 1..])
            }),
            _ => false,
        }
}

/// A Rust file named from the repo root, as the trusted base lists one: `/`-separated parts, none
/// empty, `.` or `..`, ending in `.rs`.
fn rust_file(path: &str) -> bool {
    path.ends_with(".rs")
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\\'))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TrustedBase {
    #[serde(default)]
    entry: Vec<Trusted>,
    #[serde(default)]
    proved: Vec<Proved>,
    #[serde(default)]
    untrusted: Vec<Untrusted>,
    count: Option<Count>,
}

/// A key in snake case: lowercase words joined by underscores, starting with a letter.
fn snake(key: &str) -> bool {
    key.starts_with(|ch: char| ch.is_ascii_lowercase())
        && key.split('_').all(|word| !word.is_empty())
        && key
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_')
}

/// The unit a key names as its last word (`min_volts`, `input_ratio`), if it is one of
/// [`VALUE_UNITS`].
fn unit_of(key: &str) -> Option<&'static str> {
    let (_, last) = key.rsplit_once('_')?;
    VALUE_UNITS
        .into_iter()
        .find(|unit| *unit == last)
        .filter(|_| snake(key))
}

/// An id or a claim's id: lowercase letters, digits and hyphens, and not empty.
fn plain(t: &str) -> bool {
    !t.is_empty()
        && t.chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
}

/// The record a device is, as a claim on it is cited before its `#`: a part (`DPS5005`), or a build
/// and its version (`supply/v1`). None unless it names exactly one of the two.
fn subject_of(part: Option<&str>, build: Option<&str>, version: Option<u32>) -> Option<String> {
    match (part, build, version) {
        (Some(p), None, None) => Some(p.into()),
        (None, Some(b), Some(v)) => Some(format!("{b}/v{v}")),
        _ => None,
    }
}

/// A sha256 as the records write it: 64 lowercase hex digits.
fn sha256_shaped(h: &str) -> bool {
    h.len() == 64
        && h.chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
}

/// Holds a record's claims to their shape: ids that are unique and plain, nothing empty, and
/// values that are finite and name their unit.
fn check_claims(at: &str, claims: &[Claim]) -> Result<(), String> {
    for (i, c) in claims.iter().enumerate() {
        if !plain(&c.id) {
            return Err(format!(
                "{at}: claim id {:?} must be lowercase letters, digits and hyphens",
                c.id
            ));
        }
        if claims[..i].iter().any(|d| d.id == c.id) {
            return Err(format!("{at}: claim id {} is used twice", c.id));
        }
        if c.says.is_empty() || c.referents().any(|(_, r)| r.is_empty()) {
            return Err(format!("{at}: claim {} has an empty string", c.id));
        }
        for (key, v) in &c.values {
            if unit_of(key).is_none() {
                return Err(format!(
                    "{at}: claim {} value {key} must end in its unit, one of {}",
                    c.id,
                    VALUE_UNITS.join(", ")
                ));
            }
            if !v.is_finite() {
                return Err(format!("{at}: claim {} value {key} is {v}", c.id));
            }
        }
    }
    Ok(())
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Chip => "chip",
            Kind::Module => "module",
            Kind::Product => "product",
        }
    }
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Draft => "draft",
            Status::Published => "published",
        }
    }
}

/// A record's path relative to the repo root, and its text.
#[derive(Debug, Clone)]
pub struct Source {
    pub path: String,
    pub text: String,
}

pub struct Catalogue {
    pub parts: BTreeMap<String, Part>,
    /// Each build's versions, oldest first; `versions[i].version == i + 1`.
    pub builds: BTreeMap<String, Vec<Build>>,
    /// The trusted base's entries, in the file's order.
    pub trusted_base: Vec<Trusted>,
    /// Our code that a proof holds, in the trusted base's file, in its order.
    pub proved: Vec<Proved>,
    /// Our code that nothing rests on, in the trusted base's file, in its order.
    pub untrusted: Vec<Untrusted>,
    /// The trusted base's count of lines, when the file gives one.
    pub count: Option<Count>,
    /// Every file exactly as read, the trusted base then records then drawings then site documents
    /// (the disclaimer, then `docs/`'s Markdown, then the drawings in `docs/img/`)
    /// then the lab's limits then the lab-target list then the lab log then the measurement
    /// records then the lab's sourcing then the fab's stack: the warehouse's bronze layer.
    pub sources: Vec<Source>,
    /// The lab's limits, checked. Set by [`Catalogue::with_limits`], which [`Catalogue::load`]
    /// calls; `from_sources` leaves it empty.
    pub limits: Option<tentzhen_lab::Limits>,
    /// The lab-target list, in the file's order, checked against the catalogue. Set by
    /// [`Catalogue::with_targets`], which [`Catalogue::load`] calls; `from_sources` leaves it
    /// empty, so nothing may be flashed.
    pub targets: Vec<target::Target>,
    /// The lab log's entries in the log's order, checked and chained. Set by [`Catalogue::with_log`],
    /// which [`Catalogue::load`] calls; `from_sources` leaves it empty.
    pub log: Vec<log::Entry>,
    /// The measurement records by id, checked against the catalogue and the log. Set by
    /// [`Catalogue::with_measurements`], which [`Catalogue::load`] calls, and which also holds
    /// every claim's `record` to them; `from_sources` leaves it empty and checks no `record`.
    pub measurements: BTreeMap<String, measurement::Measurement>,
    /// The lab's sourcing, in the file's order, checked against the builds and the measurement
    /// records. Set by [`Catalogue::with_sourcing`], which [`Catalogue::load`] calls;
    /// `from_sources` leaves it empty.
    pub sourcing: Vec<sourcing::Line>,
    /// Hacker Fab's stack beside the industry's, in the file's order. Set by
    /// [`Catalogue::with_fab`], which [`Catalogue::load`] calls; `from_sources` leaves it empty.
    pub fab: Vec<fab::Row>,
    /// Project #7's steps and what each shows. Set by [`Catalogue::with_steps`], which
    /// [`Catalogue::load`] calls; `from_sources` leaves it empty.
    pub steps: Vec<steps::Step>,
    /// The dock's stages and what each shows. Set by [`Catalogue::with_dock`], which
    /// [`Catalogue::load`] calls; `from_sources` leaves it empty.
    pub dock: Vec<steps::Step>,
}

impl Catalogue {
    pub fn load(root: &Path) -> Result<Self, String> {
        let base = read_source(root, &root.join(TRUSTED_BASE))?;
        let mut parts = Vec::new();
        for entry in read_dir_sorted(&root.join("parts"))? {
            if entry.extension().is_some_and(|e| e == "toml") {
                parts.push(read_source(root, &entry)?);
            }
        }
        let mut builds = Vec::new();
        for dir in read_dir_sorted(&root.join("builds"))? {
            if !dir.is_dir() {
                continue;
            }
            for entry in read_dir_sorted(&dir)? {
                if entry.extension().is_some_and(|e| e == "toml") {
                    builds.push(read_source(root, &entry)?);
                }
            }
        }
        let mut cat = Self::from_sources(&base, &parts, &builds)?;
        let mut drawings = Vec::new();
        for (name, versions) in &cat.builds {
            for b in versions {
                if let Some(d) = &b.drawing {
                    let path = root.join("builds").join(name).join(d);
                    let text = fs::read_to_string(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?;
                    drawings.push(Source {
                        path: format!("builds/{name}/{d}"),
                        text,
                    });
                }
            }
        }
        cat.sources.extend(drawings);
        // Site documents go through the warehouse like everything else the site shows.
        let disclaimer = root.join("DISCLAIMER.md");
        let text = fs::read_to_string(&disclaimer)
            .map_err(|e| format!("{}: {e}", disclaimer.display()))?;
        cat.sources.push(Source {
            path: "DISCLAIMER.md".into(),
            text,
        });
        // The docs, and the drawings they show, are site documents too: each is a page.
        for entry in read_dir_sorted(&root.join(DOCS))? {
            if entry.extension().is_some_and(|e| e == "md") {
                cat.sources.push(read_source(root, &entry)?);
            }
        }
        for entry in read_dir_sorted(&root.join(DOCS).join("img"))? {
            if entry.extension().is_some_and(|e| e == "svg") {
                cat.sources.push(read_source(root, &entry)?);
            }
        }
        // The lab's limits, checked on the way in; bronze holds their sha256 for lineage.
        let (limits, text) = tentzhen_lab::Limits::load(root)?;
        cat.sources.push(Source {
            path: tentzhen_lab::LIMITS.into(),
            text,
        });
        cat.with_limits(limits)?
            .with_targets(target::read(root)?)?
            .with_log(log::read(root)?)?
            .with_measurements(measurement::read(root)?)?
            .with_sourcing(sourcing::read(root)?)?
            .with_fab(fab::read(root)?)?
            .with_dock(steps::read_dock(root)?)?
            .with_steps(steps::read(root)?)
    }

    /// Adds the lab's limits, refusing what [`tentzhen_lab::Limits::check_with_claims`] refuses
    /// against this catalogue's claims.
    pub fn with_limits(mut self, limits: tentzhen_lab::Limits) -> Result<Self, String> {
        limits
            .check_with_claims(|c| self.claim(c).map(|c| &c.values))
            .map_err(|e| format!("{}: {e}", tentzhen_lab::LIMITS))?;
        self.limits = Some(limits);
        Ok(self)
    }

    /// Adds the lab-target list, before the log, whose flashes it holds. Refuses what
    /// [`target::parse`] refuses, and a target whose part or build version has no record.
    pub fn with_targets(mut self, list: Source) -> Result<Self, String> {
        let targets = target::parse(&list)?;
        for t in &targets {
            t.check_in(&self)?;
        }
        self.targets = targets;
        self.sources.push(list);
        Ok(self)
    }

    /// Adds the lab log's files, refusing what [`log::parse`] refuses and a flash the lab-target
    /// list does not allow ([`target`]), so it comes after [`Catalogue::with_targets`].
    pub fn with_log(mut self, files: Vec<Source>) -> Result<Self, String> {
        self.log = log::parse(&files)?;
        for e in self.log.iter().filter(|e| e.what == target::FLASH) {
            target::check_flash(&self, e)?;
        }
        self.sources.extend(files);
        Ok(self)
    }

    /// Adds the measurement records' files, after the log they cite. Refuses what
    /// [`measurement::parse`] refuses, a record that names what this catalogue or its log does not
    /// hold, and a claim whose `record` names no record that measured the claim's subject.
    pub fn with_measurements(mut self, files: Vec<Source>) -> Result<Self, String> {
        for s in &files {
            let m = measurement::parse(s)?;
            m.check_in(&self)?;
            if self.measurements.contains_key(&m.id) {
                return Err(format!("{}: record {} is given twice", s.path, m.id));
            }
            self.measurements.insert(m.id.clone(), m);
        }
        self.check_records()?;
        self.sources.extend(files);
        Ok(self)
    }

    /// Adds the lab's sourcing, after the measurement records its incoming QA cites. Refuses what
    /// [`sourcing::parse`] refuses, a line no build writes, and a `passed_qa` that names no record
    /// of the part from on or after each day its stages give.
    pub fn with_sourcing(mut self, file: Source) -> Result<Self, String> {
        let lines = sourcing::parse(&file)?;
        for l in &lines {
            l.check_in(&self)?;
        }
        self.sourcing = lines;
        self.sources.push(file);
        Ok(self)
    }

    /// Adds the dock's stages, after the trusted base and the measurement records and before the
    /// steps, refusing what [`steps::parse_dock`] refuses and a claim's `trusted` or `record` as
    /// [`Catalogue::with_steps`] does.
    pub fn with_dock(mut self, file: Source) -> Result<Self, String> {
        let dock = steps::parse_dock(&file)?;
        self.check_steps(&file.path, "stage", &dock)?;
        self.dock = dock;
        self.sources.push(file);
        Ok(self)
    }

    /// Adds project #7's steps, after the trusted base, the measurement records and the dock's
    /// stages, refusing what [`steps::parse`] refuses, a `trusted` that names no entry, a `record`
    /// that names no measurement record, a claim that a stage of the dock has by the same id, and
    /// proved code whose claim no step and no stage has with a `proof`.
    pub fn with_steps(mut self, file: Source) -> Result<Self, String> {
        let steps = steps::parse(&file)?;
        self.check_steps(&file.path, "step", &steps)?;
        let claims = || steps.iter().chain(&self.dock).flat_map(|s| &s.claim);
        for s in &self.dock {
            for c in &s.claim {
                if claims().filter(|other| other.id == c.id).count() > 1 {
                    return Err(format!(
                        "{}: claim {} is there and in {}",
                        file.path,
                        c.id,
                        steps::DOCK
                    ));
                }
            }
        }
        for p in &self.proved {
            if !claims().any(|c| c.id == p.claim && c.proof.is_some()) {
                return Err(format!(
                    "{TRUSTED_BASE}: {} names claim {:?}, which no step has with a `proof`",
                    p.id, p.claim
                ));
            }
        }
        self.steps = steps;
        self.sources.push(file);
        Ok(self)
    }

    /// Refuses a claim of a step, or of a stage of the dock, whose `trusted` names no entry or
    /// whose `record` names no measurement record.
    fn check_steps(&self, path: &str, what: &str, steps: &[steps::Step]) -> Result<(), String> {
        for s in steps {
            for c in &s.claim {
                let at = format!("{path}: {what} {}, claim {}", s.step, c.id);
                if let Some(t) = c.trusted.as_deref().filter(|t| self.trusted(t).is_none()) {
                    return Err(format!(
                        "{at} is trusted to {t:?}, which is no entry in {TRUSTED_BASE}"
                    ));
                }
                if let Some(r) = c
                    .record
                    .as_deref()
                    .filter(|r| !self.measurements.contains_key(*r))
                {
                    return Err(format!(
                        "{at} cites record {r:?}, which is no measurement record"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Adds Hacker Fab's stack beside the industry's, refusing what [`fab::parse`] refuses.
    pub fn with_fab(mut self, file: Source) -> Result<Self, String> {
        self.fab = fab::parse(&file)?;
        self.sources.push(file);
        Ok(self)
    }

    pub fn from_sources(
        base: &Source,
        part_sources: &[Source],
        build_sources: &[Source],
    ) -> Result<Self, String> {
        let TrustedBase {
            entry: mut trusted_base,
            mut proved,
            untrusted,
            count,
        } = toml::from_str(&base.text).map_err(|e| format!("{}: {e}", base.path))?;
        for e in &mut trusted_base {
            e.record = base.path.clone();
        }
        for p in &mut proved {
            p.record = base.path.clone();
        }
        for (i, e) in trusted_base.iter().enumerate() {
            if !plain(&e.id) {
                return Err(format!(
                    "{}: id {:?} must be lowercase letters, digits and hyphens",
                    base.path, e.id
                ));
            }
            if trusted_base[..i].iter().any(|d| d.id == e.id) {
                return Err(format!("{}: id {} is used twice", base.path, e.id));
            }
            if e.assumes.is_empty() {
                return Err(format!("{}: {} assumes nothing", base.path, e.id));
            }
            if e.code.is_empty() != e.lines.is_none() {
                return Err(format!(
                    "{}: {} gives its code and its lines together, or neither",
                    base.path, e.id
                ));
            }
            for (j, file) in e.code.iter().enumerate() {
                if !rust_file(file) {
                    return Err(format!(
                        "{}: {}'s file {file:?} must be a Rust file named from the repo root",
                        base.path, e.id
                    ));
                }
                let mut earlier = trusted_base[..i].iter().flat_map(|d| &d.code);
                if e.code[..j].contains(file) || earlier.any(|f| f == file) {
                    return Err(format!("{}: file {file} is listed twice", base.path));
                }
            }
        }
        for (i, p) in proved.iter().enumerate() {
            if !plain(&p.id) {
                return Err(format!(
                    "{}: id {:?} must be lowercase letters, digits and hyphens",
                    base.path, p.id
                ));
            }
            if proved[..i].iter().any(|d| d.id == p.id) || trusted_base.iter().any(|e| e.id == p.id)
            {
                return Err(format!("{}: id {} is used twice", base.path, p.id));
            }
            if p.proves.is_empty() || !plain(&p.claim) {
                return Err(format!(
                    "{}: {} says what is proved, and names its claim",
                    base.path, p.id
                ));
            }
            if p.rests_on.is_empty() {
                return Err(format!("{}: {} rests on nothing", base.path, p.id));
            }
            if let Some(r) = p
                .rests_on
                .iter()
                .find(|r| !trusted_base.iter().any(|e| &e.id == *r))
            {
                return Err(format!(
                    "{}: {} rests on {r:?}, which is no entry",
                    base.path, p.id
                ));
            }
            if p.code.is_empty() {
                return Err(format!("{}: {} proves no code", base.path, p.id));
            }
            let files: Vec<&String> = p.code.iter().chain(&p.proof).collect();
            for (j, file) in files.iter().enumerate() {
                if !rust_file(file) {
                    return Err(format!(
                        "{}: {}'s file {file:?} must be a Rust file named from the repo root",
                        base.path, p.id
                    ));
                }
                let mut earlier = trusted_base.iter().flat_map(|d| &d.code).chain(
                    proved[..i]
                        .iter()
                        .flat_map(|d| d.code.iter().chain(&d.proof)),
                );
                if files[..j].contains(file) || earlier.any(|f| f == *file) {
                    return Err(format!("{}: file {file} is listed twice", base.path));
                }
            }
        }
        for (i, u) in untrusted.iter().enumerate() {
            if !plain(&u.id) {
                return Err(format!(
                    "{}: id {:?} must be lowercase letters, digits and hyphens",
                    base.path, u.id
                ));
            }
            if untrusted[..i].iter().any(|d| d.id == u.id)
                || proved.iter().any(|p| p.id == u.id)
                || trusted_base.iter().any(|e| e.id == u.id)
            {
                return Err(format!("{}: id {} is used twice", base.path, u.id));
            }
            if u.because.is_empty() || u.code.is_empty() {
                return Err(format!(
                    "{}: {} lists its code and says why nothing rests on it",
                    base.path, u.id
                ));
            }
            for (j, file) in u.code.iter().enumerate() {
                if !rust_file(file) {
                    return Err(format!(
                        "{}: {}'s file {file:?} must be a Rust file named from the repo root",
                        base.path, u.id
                    ));
                }
                let mut earlier = trusted_base
                    .iter()
                    .flat_map(|d| &d.code)
                    .chain(proved.iter().flat_map(|d| d.code.iter().chain(&d.proof)))
                    .chain(untrusted[..i].iter().flat_map(|d| &d.code));
                if u.code[..j].contains(file) || earlier.any(|f| f == file) {
                    return Err(format!("{}: file {file} is listed twice", base.path));
                }
            }
        }
        if let Some(count) = count {
            let sums = Count {
                unproved: trusted_base.iter().filter_map(|e| e.lines).sum(),
                proved: proved.iter().map(|p| p.lines).sum(),
                proof: proved.iter().map(|p| p.proof_lines).sum(),
            };
            if count != sums {
                return Err(format!(
                    "{}: its count is {count:?}, and what it lists comes to {sums:?}",
                    base.path
                ));
            }
        }

        let mut parts = BTreeMap::new();
        for s in part_sources {
            let mut p: Part = toml::from_str(&s.text).map_err(|e| format!("{}: {e}", s.path))?;
            p.record = s.path.clone();
            check_claims(&s.path, &p.claim)?;
            if parts.contains_key(&p.part) {
                return Err(format!("{}: part {} is defined twice", s.path, p.part));
            }
            parts.insert(p.part.clone(), p);
        }

        let mut builds: BTreeMap<String, Vec<Build>> = BTreeMap::new();
        for s in build_sources {
            let mut b: Build = toml::from_str(&s.text).map_err(|e| format!("{}: {e}", s.path))?;
            b.record = s.path.clone();
            check_claims(&s.path, &b.claim)?;
            let expected = format!("builds/{}/v{}.toml", b.build, b.version);
            if s.path != expected {
                return Err(format!(
                    "{}: says build {} v{}, so it belongs at {expected}",
                    s.path, b.build, b.version
                ));
            }
            builds.entry(b.build.clone()).or_default().push(b);
        }

        for (name, versions) in &mut builds {
            versions.sort_by_key(|b| b.version);
            for (i, b) in versions.iter().enumerate() {
                let want = u32::try_from(i + 1).map_err(|e| e.to_string())?;
                if b.version != want {
                    return Err(format!(
                        "{name}: versions must run v1, v2, … without gaps; v{want} is missing"
                    ));
                }
                if b.version > 1 && b.changes.is_none() {
                    return Err(format!(
                        "{name} v{}: says nothing under `changes`",
                        b.version
                    ));
                }
            }
        }

        let cat = Catalogue {
            parts,
            builds,
            trusted_base,
            proved,
            untrusted,
            count,
            sources: std::iter::once(base)
                .chain(part_sources)
                .chain(build_sources)
                .cloned()
                .collect(),
            limits: None,
            targets: Vec::new(),
            log: Vec::new(),
            measurements: BTreeMap::new(),
            sourcing: Vec::new(),
            fab: Vec::new(),
            steps: Vec::new(),
            dock: Vec::new(),
        };
        for versions in cat.builds.values() {
            for b in versions {
                cat.check_build(b)?;
            }
        }
        cat.check_classes()?;
        cat.check_no_cycles()?;
        cat.check_trusted()?;
        Ok(cat)
    }

    /// The claim a citation names: `<part>#<id>`, or `<build>/v<n>#<id>`.
    pub fn claim(&self, citation: &str) -> Option<&Claim> {
        let (subject, id) = citation.split_once('#')?;
        let claims = match self.parts.get(subject) {
            Some(p) => &p.claim,
            None => {
                let (build, v) = subject.rsplit_once("/v")?;
                &self.version(build, v.parse().ok()?)?.claim
            }
        };
        claims.iter().find(|c| c.id == id)
    }

    /// The trusted base's entry with this id.
    pub fn trusted(&self, id: &str) -> Option<&Trusted> {
        self.trusted_base.iter().find(|e| e.id == id)
    }

    /// Every claim's `trusted` referent names an entry in the trusted base.
    fn check_trusted<'a>(&'a self) -> Result<(), String> {
        let unknown = |t: Option<&'a str>| t.filter(|t| self.trusted(t).is_none());
        let claims = self.parts.values().map(|p| (&p.record, &p.claim)).chain(
            self.builds
                .values()
                .flatten()
                .map(|b| (&b.record, &b.claim)),
        );
        for (at, claims) in claims {
            for c in claims {
                if let Some(t) = unknown(c.trusted.as_deref()) {
                    return Err(format!(
                        "{at}: claim {} is trusted to {t:?}, which is no entry in {TRUSTED_BASE}",
                        c.id
                    ));
                }
            }
        }
        Ok(())
    }

    /// Every claim's `record` referent names a measurement record, which lists the claim's subject
    /// among the devices it measured.
    fn check_records(&self) -> Result<(), String> {
        let claims = self
            .parts
            .values()
            .map(|p| (&p.record, p.part.clone(), &p.claim))
            .chain(
                self.builds
                    .values()
                    .flatten()
                    .map(|b| (&b.record, format!("{}/v{}", b.build, b.version), &b.claim)),
            );
        for (at, subject, claims) in claims {
            for c in claims {
                let Some(r) = &c.record else { continue };
                let Some(m) = self.measurements.get(r) else {
                    return Err(format!(
                        "{at}: claim {} cites record {r:?}, which is no file in {}",
                        c.id,
                        measurement::RECORDS
                    ));
                };
                if !m
                    .device
                    .iter()
                    .any(|d| d.subject().as_deref() == Some(subject.as_str()))
                {
                    return Err(format!(
                        "{at}: claim {} cites record {r}, which does not list {subject} among the \
                         devices it measured",
                        c.id
                    ));
                }
            }
        }
        Ok(())
    }

    fn check_build(&self, b: &Build) -> Result<(), String> {
        let at = format!("{} v{}", b.build, b.version);
        if b.never_a_lab_target
            .as_ref()
            .is_some_and(|w| w.trim().is_empty())
        {
            return Err(format!("{at}: never_a_lab_target says why, and is empty"));
        }
        for l in &b.line {
            match (&l.part, &l.commodity) {
                (Some(p), None) if !self.parts.contains_key(p) => {
                    return Err(format!("{at}: part {p} has no record in parts/"));
                }
                (Some(_), None) | (None, Some(_)) => {}
                _ => {
                    return Err(format!(
                        "{at}: a line names exactly one of `part` or `commodity`"
                    ));
                }
            }
            if l.qty == 0 {
                return Err(format!("{at}: a line has qty 0"));
            }
        }
        if b.uses.iter().any(|u| u.qty == 0) {
            return Err(format!("{at}: uses a build with qty 0"));
        }
        for u in &b.uses {
            if u.build == b.build {
                return Err(format!("{at}: a build cannot use itself"));
            }
            if self.version(&u.build, u.version).is_none() {
                return Err(format!(
                    "{at}: uses {} v{}, which does not exist",
                    u.build, u.version
                ));
            }
        }
        Ok(())
    }

    /// One thing, a part and its form or a commodity and its form, has one class in every build
    /// version that writes it, so the parts page lists it once, under one letter.
    fn check_classes(&self) -> Result<(), String> {
        type Thing<'a> = (Option<&'a str>, Option<&'a str>, Option<&'a str>);
        let mut seen: BTreeMap<Thing, (Class, String)> = BTreeMap::new();
        for b in self.builds.values().flatten() {
            let at = format!("{} v{}", b.build, b.version);
            for l in &b.line {
                let key = (l.part.as_deref(), l.form.as_deref(), l.commodity.as_deref());
                match seen.get(&key) {
                    Some((class, first)) if *class != l.class => {
                        let what = match (&l.part, &l.commodity, &l.form) {
                            (Some(p), _, Some(f)) => format!("{p} as {f:?}"),
                            (Some(p), _, None) => p.clone(),
                            (None, Some(c), Some(f)) => format!("{c:?} as {f:?}"),
                            (None, Some(c), None) => format!("{c:?}"),
                            (None, None, _) => String::new(),
                        };
                        return Err(format!(
                            "{at}: writes {what} as class {}, and {first} as class {}: one thing \
                             has one class",
                            l.class.as_str(),
                            class.as_str()
                        ));
                    }
                    Some(_) => {}
                    None => {
                        seen.insert(key, (l.class, at.clone()));
                    }
                }
            }
        }
        Ok(())
    }

    /// A build may not use itself through any chain of `uses`: a parts explosion must end.
    fn check_no_cycles(&self) -> Result<(), String> {
        fn visit<'a>(
            cat: &'a Catalogue,
            b: &'a Build,
            path: &mut Vec<(&'a str, u32)>,
        ) -> Result<(), String> {
            let key = (b.build.as_str(), b.version);
            if path.contains(&key) {
                let chain: Vec<String> = path.iter().map(|(n, v)| format!("{n} v{v}")).collect();
                return Err(format!(
                    "uses loop: {} -> {} v{}",
                    chain.join(" -> "),
                    key.0,
                    key.1
                ));
            }
            path.push(key);
            for u in &b.uses {
                if let Some(next) = cat.version(&u.build, u.version) {
                    visit(cat, next, path)?;
                }
            }
            path.pop();
            Ok(())
        }
        for b in self.builds.values().flatten() {
            visit(self, b, &mut Vec::new())?;
        }
        Ok(())
    }

    pub fn version(&self, name: &str, version: u32) -> Option<&Build> {
        let i = usize::try_from(version.checked_sub(1)?).ok()?;
        self.builds.get(name)?.get(i)
    }

    /// The build version that may never be a lab target, and why: `name` v`version` itself, or one
    /// it uses through any chain of `uses`.
    pub fn never_a_lab_target(&self, name: &str, version: u32) -> Option<(&Build, &str)> {
        let b = self.version(name, version)?;
        if let Some(why) = &b.never_a_lab_target {
            return Some((b, why));
        }
        b.uses
            .iter()
            .find_map(|u| self.never_a_lab_target(&u.build, u.version))
    }

    /// Every build version that uses `name` v`version`.
    pub fn used_in(&self, name: &str, version: u32) -> Vec<&Build> {
        self.builds
            .values()
            .flatten()
            .filter(|b| {
                b.uses
                    .iter()
                    .any(|u| u.build == name && u.version == version)
            })
            .collect()
    }
}

/// The files in a folder of the records under `root`, sorted, less its README: none if the folder
/// does not exist yet. The folder holds no folders.
fn read_folder(root: &Path, folder: &str) -> Result<Vec<Source>, String> {
    let dir = root.join(folder);
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for path in read_dir_sorted(&dir)? {
        if path.ends_with("README.md") {
            continue;
        }
        if path.is_dir() {
            return Err(format!("{}: {folder} holds only files", path.display()));
        }
        files.push(read_source(root, &path)?);
    }
    Ok(files)
}

fn read_dir_sorted(dir: &Path) -> Result<Vec<std::path::PathBuf>, String> {
    let mut out: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()
        .map_err(|e| format!("{}: {e}", dir.display()))?;
    out.sort();
    Ok(out)
}

fn read_source(root: &Path, path: &Path) -> Result<Source, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let rel = path.strip_prefix(root).map_err(|e| e.to_string())?;
    let rel = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/");
    Ok(Source { path: rel, text })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn src(path: &str, text: &str) -> Source {
        Source {
            path: path.into(),
            text: text.into(),
        }
    }

    /// A trusted base with one entry, `entry`.
    fn base() -> Source {
        src(
            "trusted-base.toml",
            "[[entry]]\nid = \"entry\"\nassumes = \"x\"\n",
        )
    }

    const PART: &str = "part = \"RP2350\"\nkind = \"chip\"\nis = \"microcontroller\"\n";

    fn build(name: &str, v: u32, extra: &str) -> Source {
        let changes = if v > 1 {
            "changes = \"swapped the wire\"\n"
        } else {
            ""
        };
        src(
            &format!("builds/{name}/v{v}.toml"),
            &format!(
                "build = \"{name}\"\nversion = {v}\nstatus = \"draft\"\ndoes = \"a thing\"\n{changes}{extra}"
            ),
        )
    }

    #[test]
    fn the_repo_records_load() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cat = Catalogue::load(&root).expect("records load");
        let probe = cat
            .version("debug-probe", 1)
            .expect("debug-probe v1 exists");
        assert!(
            probe
                .line
                .iter()
                .any(|l| l.part.as_deref() == Some("RP2350"))
        );
    }

    /// The numbers builds/enforcer/v1.toml states are what its parts' claims and lab/limits.toml
    /// give. Each is worked out again here, so a changed part, resistor or limit fails until the
    /// claim follows it. A bound may be rounded, but only outward.
    #[test]
    fn the_enforcer_s_numbers_follow_from_its_parts() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cat = Catalogue::load(&root).unwrap();
        let (limits, _) = tentzhen_lab::Limits::load(&root).unwrap();
        let v = |cite: &str, name: &str| -> f64 {
            let claim = cat.claim(cite).unwrap_or_else(|| panic!("no claim {cite}"));
            *claim
                .values
                .get(name)
                .unwrap_or_else(|| panic!("{cite} states no {name}"))
        };
        let e = |id: &str, name: &str| v(&format!("enforcer/v1#{id}"), name);
        // `stated` bounds `worked` from above (or below, with `sign` -1), and by less than `slack`.
        let bounds = |stated: f64, worked: f64, sign: f64, slack: f64, what: &str| {
            let over = sign * (stated - worked);
            assert!(
                (0.0..slack).contains(&over),
                "{what}: states {stated}, works out to {worked}"
            );
        };

        // The hardware cut: the divider's worst ratios, the reference's worst values over the
        // room, and the comparator's offset and hysteresis, counted in full against the cut, with
        // the offset's shift at the inputs' common mode, which sits at the reference.
        let (top, bottom) = (
            e("hardware-cut", "divider_top_ohms"),
            e("hardware-cut", "divider_bottom_ohms"),
        );
        let tol = e("hardware-cut", "resistor_tolerance_ratio");
        let drift = v("TLV3011B#reference", "reference_drift_per_kelvin_ratio")
            * e("hardware-cut", "room_half_span_kelvin");
        let slop = v("TLV3011B#offset", "max_offset_volts")
            + v("TLV3011B#hysteresis", "max_hysteresis_volts");
        let least = bottom * (1.0 - tol) / (top * (1.0 + tol) + bottom * (1.0 - tol));
        let most = bottom * (1.0 + tol) / (top * (1.0 - tol) + bottom * (1.0 + tol));
        let top_ref = v("TLV3011B#reference", "max_reference_volts") * (1.0 + drift);
        let slop = slop + top_ref * v("TLV3011B#common-mode", "common_mode_gain_ratio");
        let highest = (top_ref + slop) / least;
        let lowest = (v("TLV3011B#reference", "min_reference_volts") * (1.0 - drift) - slop) / most;
        let max_cut = e("hardware-cut", "max_cut_volts");
        bounds(max_cut, highest, 1.0, 0.001, "max_cut_volts");
        bounds(
            e("hardware-cut", "min_cut_volts"),
            lowest,
            -1.0,
            0.001,
            "min_cut_volts",
        );
        assert!(max_cut < v("RP2350#io-supply", "absolute_max_io_supply_volts"));

        // The measuring error, at the supply's ceilings, and a full scale past the fuse.
        let s = &limits.supply;
        assert_eq!(e("measuring-error", "at_volts"), s.max_volts.get());
        assert_eq!(e("measuring-error", "at_amps"), s.max_amps.get());
        let at = e("measuring-error", "at_volts");
        let volts = v("INA239#bus-voltage", "max_bus_offset_volts")
            + v("INA239#bus-voltage", "max_bus_gain_error_ratio") * at
            + v("INA239#bus-voltage", "bus_step_volts") / 2.0;
        bounds(
            e("measuring-error", "max_error_volts"),
            volts,
            1.0,
            1e-5,
            "max_error_volts",
        );
        let shunt = e("measuring-error", "shunt_ohms");
        let amps = e("measuring-error", "at_amps")
            * (v("INA239#shunt-voltage", "max_shunt_gain_error_ratio")
                + e("measuring-error", "shunt_tolerance_ratio"))
            + v("INA239#shunt-voltage", "max_shunt_offset_volts") / shunt
            + v("INA239#shunt-voltage", "shunt_step_volts") / (2.0 * shunt);
        bounds(
            e("measuring-error", "max_error_amps"),
            amps,
            1.0,
            1e-5,
            "max_error_amps",
        );
        let full = v("INA239#shunt-voltage", "shunt_full_scale_volts") / shunt;
        bounds(
            full,
            e("measuring-error", "full_scale_amps"),
            1.0,
            1e-9,
            "full_scale_amps",
        );
        assert!(
            full > s.fuse.rating_amps.get(),
            "reads any current the fuse passes"
        );

        // The switch blocks, and its gate takes, what feeds the DPS5005 if the DPS5005 fails.
        let block = e("switch-blocks-upstream", "max_block_volts");
        assert_eq!(block, v("AO3401A#ratings", "max_drain_source_volts"));
        assert!(block > s.upstream.volts.get());
        assert!(v("AO3401A#ratings", "max_gate_source_volts") > s.upstream.volts.get());

        // The gate drive, and its pull-down against erratum E9, which is at GP20's pad: the pad
        // sees ground through the series resistor and the pull-down together.
        let pull_down = e("open-when-undriven", "pull_down_ohms");
        let (drive, series) = (
            e("gate-drive", "drive_volts"),
            e("gate-drive", "series_ohms"),
        );
        assert!(series + pull_down <= v("RP2350#e9-pull-down", "max_pull_down_ohms"));
        let high = drive * pull_down / (series + pull_down);
        bounds(
            e("gate-drive", "en_high_volts"),
            high,
            -1.0,
            0.01,
            "en_high_volts",
        );
        assert!(e("gate-drive", "en_high_volts") >= v("AO3400A#on-resistance", "gate_drive_volts"));
        assert!(drive / series <= v("TLV3011B#output", "output_sink_amps"));
        assert_eq!(
            e("gate-drive", "en_low_volts"),
            v("TLV3011B#output", "max_output_low_volts")
        );
        assert!(e("gate-drive", "en_low_volts") < v("AO3400A#threshold", "min_threshold_volts"));
        for part in ["INA239#supply", "TLV3011B#supply"] {
            assert!((v(part, "min_supply_volts")..=v(part, "max_supply_volts")).contains(&drive));
        }
    }

    /// Copies a file, or a folder and everything in it.
    fn copy(from: &Path, to: &Path) {
        if from.is_dir() {
            for entry in fs::read_dir(from).unwrap() {
                let entry = entry.unwrap();
                copy(&entry.path(), &to.join(entry.file_name()));
            }
        } else {
            fs::create_dir_all(to.parent().unwrap()).unwrap();
            fs::copy(from, to).unwrap();
        }
    }

    /// `load` reads the lab log and the measurement records from disk, and holds a claim's `record`
    /// to them, and a flash in the log to the lab-target list: a copy of the repo's records, in a
    /// folder of its own, with a claim that cites one and a flash.
    #[test]
    fn load_holds_claims_to_the_records_on_disk() {
        let root =
            std::env::temp_dir().join(format!("tentzhen-records-{}-load", std::process::id()));
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for path in [
            TRUSTED_BASE,
            "DISCLAIMER.md",
            "parts",
            "builds",
            tentzhen_lab::LIMITS,
            target::TARGETS,
            sourcing::SOURCING,
            fab::STACK,
            steps::STEPS,
            steps::DOCK,
            DOCS,
        ] {
            copy(&repo.join(path), &root.join(path));
        }
        // The repo's log and measurement records aren't copied, since this test writes its own, so
        // the steps' and the dock's claims that cite one are left without it.
        for file in [steps::STEPS, steps::DOCK] {
            let copy = root.join(file);
            let text: String = fs::read_to_string(&copy)
                .unwrap()
                .lines()
                .filter(|l| !l.starts_with("record = "))
                .flat_map(|l| [l, "\n"])
                .collect();
            fs::write(&copy, text).unwrap();
        }
        let rp2350 = root.join("parts/rp2350.toml");
        let text = fs::read_to_string(&rp2350).unwrap();
        let claim = "\n[[claim]]\nid = \"draw\"\nsays = \"x\"\nrecord = \"2026-09-21-draw\"\n";
        fs::write(&rp2350, format!("{text}{claim}")).unwrap();
        let err = Catalogue::load(&root).err().unwrap_or_default();
        assert!(
            err.contains(
                "claim draw cites record \"2026-09-21-draw\", which is no file in lab/records"
            ),
            "{err}"
        );
        let seen = log::append(
            &root,
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_000),
            "person:jon",
            "board.look",
            BTreeMap::new(),
            BTreeMap::from([("seen".into(), log::Datum::Flag(true))]),
        )
        .unwrap();
        let path = format!("{}/2026-09-21-draw.toml", measurement::RECORDS);
        fs::create_dir_all(root.join(measurement::RECORDS)).unwrap();
        fs::write(
            root.join(&path),
            format!(
                "measures = \"x\"\nsetup = \"x\"\nlog = {{ first = \"{0}\", last = \"{0}\" }}\n\n\
                 [[device]]\npart = \"RP2350\"\n\n[results]\nseen = true\n",
                seen.sha256
            ),
        )
        .unwrap();
        let cat = Catalogue::load(&root).unwrap();
        assert_eq!(cat.log.len(), 1);
        assert_eq!(cat.measurements["2026-09-21-draw"].log.first, seen.sha256);
        // The dock's stages load too.
        assert!(!cat.dock.is_empty() && cat.dock[0].step == 1);
        // Project #7's steps load with the rest, so closing a step with a claim unknown stops them.
        assert!(cat.steps.len() >= 2 && cat.steps[0].closed && !cat.steps[1].closed);
        let steps_file = root.join(steps::STEPS);
        let steps_text = fs::read_to_string(&steps_file).unwrap();
        let reopened = steps_text.replacen("closed = false", "closed = true", 1);
        assert_ne!(reopened, steps_text);
        fs::write(&steps_file, reopened).unwrap();
        let err = Catalogue::load(&root).err().unwrap_or_default();
        assert!(err.contains("is unknown"), "{err}");
        fs::write(&steps_file, steps_text).unwrap();
        for file in [
            path.as_str(),
            "lab/log/2026-09-21.jsonl",
            target::TARGETS,
            steps::STEPS,
            steps::DOCK,
        ] {
            assert!(
                cat.sources.iter().any(|s| s.path == file),
                "{file} is in bronze"
            );
        }
        // The log takes a flash the list refuses, so it keeps what happened, and the records stop
        // loading until the list allows it.
        let flash = |key: &str, value: &str| (key.to_string(), log::Datum::Text(value.into()));
        log::append(
            &root,
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_790_000_060),
            "agent:claude",
            target::FLASH,
            BTreeMap::from([
                flash("target", "pico-1"),
                flash("serial", "E661"),
                flash("image_sha256", &"c".repeat(64)),
            ]),
            BTreeMap::from([("done".into(), log::Datum::Flag(true))]),
        )
        .unwrap();
        let err = Catalogue::load(&root).err().unwrap_or_default();
        assert!(
            err.contains("flashes pico-1, which is no target in lab/targets.toml"),
            "{err}"
        );
        let list = root.join(target::TARGETS);
        let text = fs::read_to_string(&list).unwrap();
        let pico = "[[target]]\nid = \"pico-1\"\npart = \"RP2350\"\nserial = \"E661\"\n\
                    listed = \"2026-09-21\"\napproved_by = \"person:jon\"\n";
        fs::write(&list, format!("{text}\n{pico}")).unwrap();
        let cat = Catalogue::load(&root).unwrap();
        assert_eq!((cat.log.len(), cat.targets.len()), (2, 1));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn no_record_can_type_a_grade() {
        let typed = "[[claim]]\nid = \"a\"\nsays = \"x\"\ngrade = \"proven\"\n";
        let err = Catalogue::from_sources(&base(), &[], &[build("probe", 1, typed)])
            .err()
            .unwrap_or_default();
        assert!(err.contains("unknown field `grade`"), "{err}");
    }

    #[test]
    fn a_part_can_carry_claims() {
        let part = format!("{PART}[[claim]]\nid = \"io\"\nsays = \"x\"\ntrusted = \"entry\"\n");
        let cat =
            Catalogue::from_sources(&base(), &[src("parts/rp2350.toml", &part)], &[]).unwrap();
        let c = &cat.parts["RP2350"].claim[0];
        assert_eq!(c.referents().collect::<Vec<_>>(), [("trusted", "entry")]);
    }

    #[test]
    fn a_trusted_referent_names_an_entry_in_the_trusted_base() {
        let claim = "[[claim]]\nid = \"a\"\nsays = \"x\"\ntrusted = \"nope\"\n";
        let err = Catalogue::from_sources(&base(), &[], &[build("probe", 1, claim)])
            .err()
            .unwrap_or_default();
        assert!(
            err.contains("builds/probe/v1.toml: claim a is trusted to \"nope\", which is no entry"),
            "{err}"
        );
        let part = format!("{PART}{claim}");
        let err = Catalogue::from_sources(&base(), &[src("parts/rp2350.toml", &part)], &[])
            .err()
            .unwrap_or_default();
        assert!(
            err.contains("parts/rp2350.toml: claim a is trusted to \"nope\""),
            "{err}"
        );
    }

    #[test]
    fn the_trusted_base_keeps_its_shape() {
        let refused = |text: &str, because: &str| {
            let err = Catalogue::from_sources(&src(TRUSTED_BASE, text), &[], &[])
                .err()
                .unwrap_or_default();
            assert!(err.contains(because), "{because}: {err}");
        };
        let entry = |id: &str, assumes: &str| {
            format!("[[entry]]\nid = \"{id}\"\nassumes = \"{assumes}\"\n")
        };
        refused(&entry("Silicon", "x"), "lowercase letters");
        refused(&entry("", "x"), "lowercase letters");
        refused(
            &format!("{}{}", entry("a", "x"), entry("a", "y")),
            "id a is used twice",
        );
        refused(&entry("a", ""), "a assumes nothing");
        refused("[[entry]]\nid = \"a\"\n", "missing field `assumes`");
        let two = format!("{}{}", entry("b", "y"), entry("a", "x"));
        let cat = Catalogue::from_sources(&src(TRUSTED_BASE, &two), &[], &[]).unwrap();
        let ids: Vec<&str> = cat.trusted_base.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["b", "a"], "entries keep the file's order");

        // Code of ours: its files and their lines, together.
        let ours = |id: &str, code: &str| format!("{}code = [{code}]\nlines = 3\n", entry(id, "x"));
        let cat = Catalogue::from_sources(
            &src(
                TRUSTED_BASE,
                &ours("a", "\"a/src/lib.rs\", \"a/src/main.rs\""),
            ),
            &[],
            &[],
        )
        .unwrap();
        assert_eq!(cat.trusted_base[0].code, ["a/src/lib.rs", "a/src/main.rs"]);
        assert_eq!(cat.trusted_base[0].lines, Some(3));
        let together = "gives its code and its lines together, or neither";
        refused(&ours("a", ""), together);
        refused(&format!("{}lines = 3\n", entry("a", "x")), together);
        refused(&format!("{}code = [\"a.rs\"]\n", entry("a", "x")), together);
        for bad in [
            "/a.rs",
            "a/../b.rs",
            "./a.rs",
            "a//b.rs",
            "a\\\\b.rs",
            "a.toml",
            "a/",
        ] {
            refused(
                &ours("a", &format!("\"{bad}\"")),
                "must be a Rust file named from the repo root",
            );
        }
        refused(
            &ours("a", "\"a.rs\", \"a.rs\""),
            "file a.rs is listed twice",
        );
        refused(
            &format!(
                "{}{}",
                ours("a", "\"a.rs\""),
                ours("b", "\"b.rs\", \"a.rs\"")
            ),
            "file a.rs is listed twice",
        );

        // Code of ours that a proof holds, its proof, and the count of all three.
        let item = "[[proved]]\nid = \"reader\"\nproves = \"x\"\nclaim = \"c\"\n\
                    rests_on = [\"layout\"]\ncode = [\"r.rs\"]\nlines = 5\n\
                    proof = [\"p.rs\"]\nproof_lines = 7\n";
        let count = "[count]\nunproved = 3\nproved = 5\nproof = 7\n";
        let whole = format!("{}{item}{count}", ours("layout", "\"l.rs\""));
        let cat = Catalogue::from_sources(&src(TRUSTED_BASE, &whole), &[], &[]).unwrap();
        assert_eq!(cat.proved.len(), 1);
        assert_eq!(cat.proved[0].code, ["r.rs"]);
        assert_eq!(cat.proved[0].proof, ["p.rs"]);
        assert_eq!((cat.proved[0].lines, cat.proved[0].proof_lines), (5, 7));
        assert_eq!(cat.proved[0].record, TRUSTED_BASE);
        assert_eq!(
            cat.count,
            Some(Count {
                unproved: 3,
                proved: 5,
                proof: 7
            })
        );
        let no_count = whole.replace(count, "");
        let cat = Catalogue::from_sources(&src(TRUSTED_BASE, &no_count), &[], &[]).unwrap();
        assert_eq!(cat.count, None, "a file may give no count");
        let no_proof = whole
            .replace("proof = [\"p.rs\"]\nproof_lines = 7\n", "proof_lines = 0\n")
            .replace("proof = 7", "proof = 0");
        assert!(Catalogue::from_sources(&src(TRUSTED_BASE, &no_proof), &[], &[]).is_ok());
        for (old, new, because) in [
            ("id = \"reader\"", "id = \"Reader\"", "lowercase letters"),
            (
                "id = \"reader\"",
                "id = \"layout\"",
                "id layout is used twice",
            ),
            ("proves = \"x\"", "proves = \"\"", "says what is proved"),
            ("claim = \"c\"", "claim = \"a claim\"", "names its claim"),
            (
                "rests_on = [\"layout\"]",
                "rests_on = []",
                "rests on nothing",
            ),
            (
                "rests_on = [\"layout\"]",
                "rests_on = [\"layout\", \"nothing\"]",
                "rests on \"nothing\", which is no entry",
            ),
            ("code = [\"r.rs\"]", "code = []", "proves no code"),
            (
                "code = [\"r.rs\"]",
                "code = [\"r.toml\"]",
                "must be a Rust file named from the repo root",
            ),
            (
                "proof = [\"p.rs\"]",
                "proof = [\"../p.rs\"]",
                "must be a Rust file named from the repo root",
            ),
            (
                "code = [\"r.rs\"]",
                "code = [\"l.rs\"]",
                "file l.rs is listed twice",
            ),
            (
                "proof = [\"p.rs\"]",
                "proof = [\"r.rs\"]",
                "file r.rs is listed twice",
            ),
            (
                "code = [\"r.rs\"]",
                "code = [\"r.rs\", \"r.rs\"]",
                "file r.rs is listed twice",
            ),
            ("lines = 5\n", "", "missing field `lines`"),
            ("proof_lines = 7\n", "", "missing field `proof_lines`"),
            ("claim = \"c\"\n", "", "missing field `claim`"),
            (
                "proves = \"x\"",
                "proves = \"x\"\nby = \"y\"",
                "unknown field `by`",
            ),
            ("unproved = 3", "unproved = 4", "its count is"),
            ("proved = 5", "proved = 6", "its count is"),
            ("proof = 7", "proof = 8", "its count is"),
            ("proof = 7", "proof = 7\nspecs = 1", "unknown field `specs`"),
            ("proof = 7\n", "", "missing field `proof`"),
        ] {
            assert_eq!(whole.matches(old).count(), 1, "{old}");
            refused(&whole.replace(old, new), because);
        }
        let its_code = item
            .replace("id = \"reader\"", "id = \"other\"")
            .replace("p.rs", "q.rs");
        refused(
            &format!("{}{item}{its_code}", ours("layout", "\"l.rs\"")),
            "file r.rs is listed twice",
        );
        let twice = format!(
            "{whole}{}",
            item.replace("r.rs", "s.rs").replace("p.rs", "q.rs")
        );
        refused(&twice, "id reader is used twice");
        let again = item
            .replace("id = \"reader\"", "id = \"other\"")
            .replace("r.rs", "s.rs");
        refused(
            &format!("{}{item}{again}", ours("layout", "\"l.rs\"")),
            "file p.rs is listed twice",
        );

        // Code of ours that nothing rests on, which is in no count.
        let app = "[[untrusted]]\nid = \"app\"\nbecause = \"y\"\ncode = [\"u.rs\"]\n";
        let whole = format!("{}{item}{app}{count}", ours("layout", "\"l.rs\""));
        let cat = Catalogue::from_sources(&src(TRUSTED_BASE, &whole), &[], &[]).unwrap();
        assert_eq!(cat.untrusted.len(), 1);
        assert_eq!(cat.untrusted[0].code, ["u.rs"]);
        let app_too = app.replace("\"app\"", "\"other\"");
        for (new, because) in [
            (app.replace("\"app\"", "\"App\""), "lowercase letters"),
            (
                app.replace("\"app\"", "\"layout\""),
                "id layout is used twice",
            ),
            (
                app.replace("\"app\"", "\"reader\""),
                "id reader is used twice",
            ),
            (app.replace("\"y\"", "\"\""), "says why nothing rests on it"),
            (app.replace("\"u.rs\"", ""), "says why nothing rests on it"),
            (
                app.replace("u.rs", "u"),
                "must be a Rust file named from the repo root",
            ),
            (app.replace("u.rs", "l.rs"), "file l.rs is listed twice"),
            (app.replace("u.rs", "r.rs"), "file r.rs is listed twice"),
            (app.replace("u.rs", "p.rs"), "file p.rs is listed twice"),
            (
                app.replace("\"u.rs\"", "\"u.rs\", \"u.rs\""),
                "file u.rs is listed twice",
            ),
            (format!("{app}{app}"), "id app is used twice"),
            (format!("{app}{app_too}"), "file u.rs is listed twice"),
            (format!("{app}lines = 1\n"), "unknown field `lines`"),
            (
                app.replace("because = \"y\"\n", ""),
                "missing field `because`",
            ),
        ] {
            refused(&whole.replace(app, &new), because);
        }
    }

    #[test]
    fn a_line_of_code_is_neither_blank_nor_a_comment_and_comes_before_the_tests() {
        let file = "//! A crate.\n\
                    \n\
                    /// A function.\n\
                    fn a() {\n\
                    \x20   // a comment\n\
                    \x20   let x = 1; // counted\n\
                    \x20   \n\
                    }\n\
                    \x20 #[cfg(test)]\n\
                    mod tests {\n\
                    \x20   fn b() {}\n\
                    }\n";
        assert_eq!(lines_of_code(file), 3);
        assert_eq!(lines_of_code(""), 0);
        assert_eq!(lines_of_code("#[cfg(test)]\nfn a() {}\n"), 0);
        assert_eq!(
            lines_of_code("#[cfg(not(test))]\nfn a() {}\n"),
            2,
            "only #[cfg(test)] starts the tests"
        );
    }

    /// Project #7's steps: in order, each saying what it shows with claims, closed only when no
    /// claim is unknown and the step before is closed, and each `trusted` or `record` naming what
    /// exists.
    #[test]
    fn a_step_is_closed_only_when_none_of_its_claims_is_unknown() {
        let shown = "[[step.claim]]\nid = \"a\"\nsays = \"x\"\ntest = \"p t\"\n";
        let unknown = "[[step.claim]]\nid = \"b\"\nsays = \"y\"\n";
        let step = |n: u32, closed: bool, claims: &str| {
            format!("[[step]]\nstep = {n}\nclosed = {closed}\nshows = \"s\"\n\n{claims}\n")
        };
        let parse = |text: String| steps::parse(&src(steps::STEPS, &text));
        assert!(
            parse(step(0, true, shown) + &step(1, false, &format!("{shown}{unknown}"))).is_ok()
        );
        for (text, why) in [
            (step(1, true, shown), "a first step that isn't 0"),
            (
                step(0, true, shown) + &step(2, false, unknown),
                "a step skipped",
            ),
            (
                step(0, true, &format!("{shown}{unknown}")),
                "closed with a claim unknown",
            ),
            (
                step(0, false, unknown) + &step(1, true, shown),
                "closed after an open step",
            ),
            (step(0, true, ""), "no claims"),
            (
                step(0, true, shown).replace("shows = \"s\"", "shows = \" \""),
                "nothing shown",
            ),
            (
                step(0, true, &shown.replace("id = \"a\"", "id = \"A\"")),
                "a claim out of shape",
            ),
            (
                step(0, true, shown).replace("closed", "done"),
                "an unknown field",
            ),
        ] {
            assert!(parse(text).is_err(), "{why}");
        }
        let with = |claims: &str| {
            Catalogue::from_sources(&base(), &[], &[])
                .unwrap()
                .with_steps(src(steps::STEPS, &step(0, true, claims)))
        };
        let trusted =
            |to: &str| format!("[[step.claim]]\nid = \"a\"\nsays = \"x\"\ntrusted = \"{to}\"\n");
        assert!(with(&trusted("entry")).is_ok());
        assert!(
            with(&trusted("nothing")).is_err(),
            "a trusted naming no entry"
        );
        let record = "[[step.claim]]\nid = \"a\"\nsays = \"x\"\nrecord = \"nothing\"\n";
        assert!(with(record).is_err(), "a record naming no record");

        // Proved code names a claim that some step has with a `proof`.
        let proved = |claim: &str, claims: &str| {
            let text = format!(
                "{}[[proved]]\nid = \"reader\"\nproves = \"x\"\nclaim = \"{claim}\"\n\
                 rests_on = [\"entry\"]\ncode = [\"r.rs\"]\nlines = 1\nproof_lines = 0\n",
                base().text
            );
            Catalogue::from_sources(&src(TRUSTED_BASE, &text), &[], &[])
                .unwrap()
                .with_steps(src(steps::STEPS, &step(0, true, claims)))
        };
        let proven = "[[step.claim]]\nid = \"p\"\nsays = \"x\"\nproof = \"r.rs; Verus 1\"\n";
        assert!(proved("p", &format!("{shown}{proven}")).is_ok());
        for (claim, claims, why) in [
            ("q", format!("{shown}{proven}"), "a claim no step has"),
            (
                "a",
                format!("{shown}{proven}"),
                "a claim that is tested, not proven",
            ),
            (
                "p",
                shown.to_string(),
                "a claim no step has, with no proof in any",
            ),
        ] {
            let err = proved(claim, &claims).err().unwrap_or_default();
            assert!(
                err.contains("which no step has with a `proof`"),
                "{why}: {err}"
            );
        }
    }

    /// The dock's stages are held as the steps are, but begin at 1; proved code may name a claim of
    /// theirs; and no claim's id is both a step's and a stage's.
    #[test]
    fn the_dock_s_stages_are_held_as_steps_are() {
        let shown = "[[stage.claim]]\nid = \"a\"\nsays = \"x\"\ntest = \"p t\"\n";
        let unknown = "[[stage.claim]]\nid = \"b\"\nsays = \"y\"\n";
        let stage = |n: u32, closed: bool, claims: &str| {
            format!("[[stage]]\nstage = {n}\nclosed = {closed}\nshows = \"s\"\n\n{claims}\n")
        };
        let with = |text: &str| {
            Catalogue::from_sources(&base(), &[], &[])
                .unwrap()
                .with_dock(src(steps::DOCK, text))
        };
        let good = stage(1, true, shown) + &stage(2, false, unknown);
        assert_eq!(with(&good).unwrap().dock.len(), 2);
        for (text, why) in [
            (stage(0, true, shown), "stages go 1, 2"),
            (good.replace("stage = 2", "stage = 3"), "stages go 1, 2"),
            (stage(1, true, unknown), "claim b is unknown"),
            (
                stage(1, false, unknown) + &stage(2, true, shown),
                "closed after an open stage",
            ),
            (good.replace("[[stage", "[[step"), "unknown field `step`"),
            (
                stage(
                    1,
                    false,
                    &shown.replace("test = \"p t\"", "trusted = \"no\""),
                ),
                "stage 1, claim a is trusted to \"no\"",
            ),
            (
                stage(
                    1,
                    false,
                    &shown.replace("test = \"p t\"", "record = \"no\""),
                ),
                "stage 1, claim a cites record \"no\"",
            ),
        ] {
            let err = with(&text).err().unwrap_or_default();
            assert!(err.contains(why), "{why}: {err}");
        }
        let text = format!(
            "{}[[proved]]\nid = \"reader\"\nproves = \"x\"\nclaim = \"p\"\n\
             rests_on = [\"entry\"]\ncode = [\"r.rs\"]\nlines = 1\nproof_lines = 0\n",
            base().text
        );
        let both = |claim: &str, step_s: &str| {
            Catalogue::from_sources(&src(TRUSTED_BASE, &text), &[], &[])
                .unwrap()
                .with_dock(src(steps::DOCK, &stage(1, true, claim)))
                .unwrap()
                .with_steps(src(
                    steps::STEPS,
                    &format!("[[step]]\nstep = 0\nclosed = true\nshows = \"s\"\n\n{step_s}\n"),
                ))
                .err()
        };
        let proven = "[[stage.claim]]\nid = \"p\"\nsays = \"x\"\nproof = \"r.rs; Verus 1\"\n";
        let of_step = shown.replace("stage", "step");
        assert_eq!(both(proven, &of_step), None);
        let err = both(shown, &of_step.replace("\"a\"", "\"c\"")).unwrap();
        assert!(err.contains("which no step has with a `proof`"), "{err}");
        let err = both(proven, &of_step.replace("\"a\"", "\"p\"")).unwrap();
        assert!(err.contains("claim p is there and in"), "{err}");
    }

    #[test]
    fn a_line_for_verus_is_a_contract_s_or_one_kept_for_verus_alone() {
        let file = "#[cfg(verus_keep_ghost)]\n\
                    use vstd::prelude::*;\n\
                    \n\
                    /// A function.\n\
                    #[cfg_attr(verus_keep_ghost, verus_verify)]\n\
                    #[cfg_attr(verus_keep_ghost, verus_spec(r =>\n\
                    \x20   ensures\n\
                    \n\
                    \x20       // why\n\
                    \x20       r == f(a)[(0)],\n\
                    ))]\n\
                    fn a() -> u8 {\n\
                    \x20   1\n\
                    }\n";
        assert_eq!(lines_of_code(file), 10);
        assert_eq!(lines_for_verus(file), 7, "all but the function's three");
        for (text, lines, why) in [
            ("", 0, "nothing"),
            ("fn a() {}\n", 0, "code"),
            (
                "#[cfg_attr(kani, derive(kani::Arbitrary))]\nstruct A;\n",
                0,
                "an attribute for another tool",
            ),
            (
                "#[cfg(verus_keep_ghost)]\nmod layout;\nmod reader;\n",
                2,
                "a module kept for Verus, and not the one after it",
            ),
            (
                "#[cfg(verus_keep_ghost)]\n// why\n\nuse a::*;\nuse b::*;\n",
                2,
                "a comment and a blank line between the two",
            ),
            (
                "#[cfg(verus_keep_ghost)]\n#[cfg_attr(verus_keep_ghost, verus_verify)]\nfn a() {}\n",
                3,
                "an attribute between the two",
            ),
            (
                "#[cfg(verus_keep_ghost)]\n// why\n",
                1,
                "a comment after it, and no code",
            ),
            (
                "#[cfg(not(verus_keep_ghost))]\nmod plain;\n",
                0,
                "a module kept from Verus",
            ),
            (
                "    #[cfg_attr(verus_keep_ghost, verus_spec(r =>\n        ensures r == 1,\n    ))]\n    fn a() {}\n",
                3,
                "a contract in an impl, indented",
            ),
            (
                "#[cfg_attr(verus_keep_ghost, verifier::rlimit(100))]\nfn a() {}\n",
                1,
                "an attribute on one line",
            ),
            (
                "fn a() {}\n#[cfg(test)]\n#[cfg_attr(verus_keep_ghost, verus_verify)]\nmod tests;\n",
                0,
                "after the tests begin",
            ),
            (
                "#[cfg_attr(verus_keep_ghost, verus_spec(r =>\n    ensures r == 1,\n)]\nfn a() {}\n",
                4,
                "a contract that does not end as one is written takes what follows",
            ),
        ] {
            assert_eq!(lines_for_verus(text), lines, "{why}");
            assert!(lines_for_verus(text) <= lines_of_code(text), "{why}");
        }
    }

    /// The count stops at a file's first `#[cfg(test)]`, so nothing but its tests may follow it.
    #[test]
    fn a_file_s_tests_come_last() {
        let code = "fn a() {}\n";
        let inline =
            "#[cfg(test)]\nmod tests {\n    fn b() {}\n\n    #[test]\n    fn c() {}\n}\n\n";
        for (text, why) in [
            (code.to_string(), "no tests"),
            (
                format!("{code}\n#[cfg(test)]\nmod tests;\n"),
                "a test module in its own file",
            ),
            (format!("{code}{inline}"), "a test module in this file"),
        ] {
            assert!(tests_come_last(&text), "{why}");
        }
        for (text, why) in [
            (
                format!("#[cfg(test)]\nuse std::vec;\n{code}{inline}"),
                "on something else",
            ),
            (
                format!("{code}#[cfg(test)]\npub mod tests;\n"),
                "a module that isn't private",
            ),
            (
                format!("{code}#[cfg(test)]\nmod tests;\nfn d() {{}}\n"),
                "code after it",
            ),
            (
                format!("{code}{inline}fn d() {{}}\n"),
                "code after its module",
            ),
            (
                format!("impl A {{\n    #[cfg(test)]\n    fn t() {{}}\n}}\n{inline}"),
                "indented",
            ),
            (
                format!("{code}    #[cfg(test)]\nmod tests;\n"),
                "indented, on its module",
            ),
            (
                format!("{code}#[cfg(test)]\nmod tests {{\nfn b() {{}}\n}}\n"),
                "not as rustfmt lays it out",
            ),
            (
                format!("{code}#[cfg(test)]\nmod tests {{\n    fn b() {{}}\n"),
                "no end",
            ),
        ] {
            assert!(!tests_come_last(&text), "{why}");
        }
    }

    /// The size of what is trusted, counted in CI (`docs/riscv-computer.md`, "The proof bar"): each
    /// entry for code of ours gives the lines of code its files hold, and they hold that many.
    #[test]
    fn our_trusted_code_has_the_lines_its_entry_gives() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cat = repo();
        let ours: Vec<&Trusted> = cat
            .trusted_base
            .iter()
            .filter(|e| !e.code.is_empty())
            .collect();
        assert!(!ours.is_empty(), "no entry gives code of ours");
        // What nothing rests on has no count to be held to, but its files are there.
        for file in cat.untrusted.iter().flat_map(|u| &u.code) {
            assert!(root.join(file).is_file(), "{TRUSTED_BASE}: no {file}");
        }
        for e in ours {
            let lines: u32 = e
                .code
                .iter()
                .map(|file| {
                    let text = fs::read_to_string(root.join(file))
                        .unwrap_or_else(|err| panic!("{TRUSTED_BASE}: {}: {file}: {err}", e.id));
                    assert!(
                        tests_come_last(&text),
                        "{TRUSTED_BASE}: {}: {file}: something besides its tests follows its first \
                         #[cfg(test)], which the count stops at",
                        e.id
                    );
                    lines_of_code(&text)
                })
                .sum();
            assert_eq!(
                e.lines,
                Some(lines),
                "{TRUSTED_BASE}: {} gives {:?} lines; its files hold {lines}",
                e.id,
                e.lines
            );
        }
    }

    /// The other side of the count (`docs/riscv-computer.md`, "What carries from baleen"): each
    /// `[[proved]]` gives the lines of its code, which are its files' less their lines for Verus
    /// alone ([`lines_for_verus`]), and of its proof, which are its proof's files' and those
    /// lines; the files hold that many. And the file gives its count, which the load holds to
    /// the sums of what it lists.
    #[test]
    fn our_proved_code_and_its_proof_have_the_lines_given() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let cat = repo();
        assert!(
            !cat.proved.is_empty(),
            "nothing of ours is listed as proved"
        );
        for p in &cat.proved {
            let read = |file: &String| {
                let text = fs::read_to_string(root.join(file))
                    .unwrap_or_else(|err| panic!("{TRUSTED_BASE}: {}: {file}: {err}", p.id));
                assert!(
                    tests_come_last(&text),
                    "{TRUSTED_BASE}: {}: {file}: something besides its tests follows its first \
                     #[cfg(test)], which the count stops at",
                    p.id
                );
                text
            };
            let (mut code, mut proof) = (0, 0);
            for file in &p.code {
                let text = read(file);
                let contracts = lines_for_verus(&text);
                code += lines_of_code(&text) - contracts;
                proof += contracts;
            }
            for file in &p.proof {
                proof += lines_of_code(&read(file));
            }
            assert_eq!(
                (p.lines, p.proof_lines),
                (code, proof),
                "{TRUSTED_BASE}: {} gives {} lines of code and {} of proof; its files hold \
                 {code} and {proof}",
                p.id,
                p.lines,
                p.proof_lines
            );
        }
        let count = cat.count.expect("the trusted base gives its count");
        assert_eq!(
            count,
            Count {
                unproved: cat.trusted_base.iter().filter_map(|e| e.lines).sum(),
                proved: cat.proved.iter().map(|p| p.lines).sum(),
                proof: cat.proved.iter().map(|p| p.proof_lines).sum(),
            }
        );
    }

    fn repo() -> Catalogue {
        Catalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap()
    }

    /// The trusted base states the DPS5005's numbers in words; its claim must carry the same ones.
    #[test]
    fn the_dps_input_numbers_are_the_trusted_base_s() {
        let cat = repo();
        let c = cat.claim("DPS5005#input-range").unwrap();
        let entry = &cat.trusted(c.trusted.as_deref().unwrap()).unwrap().assumes;
        let v = |name: &str| c.values[name];
        for said in [
            format!("{}–{} V", v("min_input_volts"), v("max_input_volts")),
            format!("{} ×", v("input_ratio")),
        ] {
            assert!(
                entry.contains(&said),
                "the trusted base does not say {said:?}"
            );
        }
    }

    #[test]
    fn a_citation_names_a_claim_on_a_part_or_a_build_version() {
        let cat = repo();
        assert_eq!(cat.claim("DPS5005#input-range").unwrap().id, "input-range");
        for version in ["debug-probe/v1#enumerates", "debug-probe/v2#enumerates"] {
            assert_eq!(cat.claim(version).unwrap().id, "enumerates");
        }
        for none in [
            "DPS5005#input-rnage",
            "DPS5005",
            "dps5005#input-range",
            "debug-probe/v3#enumerates",
            "debug-probe/vx#enumerates",
            "debug-probe#enumerates",
        ] {
            assert!(cat.claim(none).is_none(), "{none}");
        }
    }

    /// The limits are checked against the catalogue's own claims: change one and they are refused.
    #[test]
    fn the_limits_are_held_to_the_claims_they_cite() {
        let refused = |cat: Catalogue, because: &str| {
            let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
            let (limits, _) = tentzhen_lab::Limits::load(&root).unwrap();
            let err = cat.with_limits(limits).err().unwrap_or_default();
            assert!(err.contains(because), "{because}: {err}");
        };
        let mut raised = repo();
        let dps = raised.parts.get_mut("DPS5005").unwrap();
        dps.claim[0].values.insert("min_input_volts".into(), 7.0);
        refused(
            raised,
            "lab/limits.toml: [supply.upstream] volts is 6.5 V, below the 7.5 V",
        );
        let mut gone = repo();
        gone.parts.get_mut("DPS5005").unwrap().claim.remove(1);
        refused(gone, "rests on DPS5005#current-limit, which is no claim");
        let mut lower = repo();
        let rp2350 = lower.parts.get_mut("RP2350").unwrap();
        rp2350.claim[0]
            .values
            .insert("max_io_supply_volts".into(), 3.3);
        refused(
            lower,
            "pico_3v3.max_volts: is 3.4, above RP2350#io-supply's max_io_supply_volts of 3.3",
        );
    }

    // What lab/limits.toml's comments say about its values, with the claims they rest on.

    fn dps_floor(cat: &Catalogue) -> f64 {
        let v = &cat.claim("DPS5005#input-range").unwrap().values;
        let limits = cat.limits.as_ref().unwrap();
        limits
            .supply
            .dps_input_floor(v["min_input_volts"], v["input_ratio"])
    }

    #[test]
    fn the_dps_needs_6_5_volts_in_for_3v4_out() {
        let cat = repo();
        let err = cat.claim("bench-supply#setting-error").unwrap().values["setting_error_volts"];
        assert_eq!(dps_floor(&cat), 6.0);
        assert_eq!(dps_floor(&cat) + err, 6.5);
    }

    #[test]
    fn the_pico_ceiling_is_230_mv_under_the_rp2350_s_maximum() {
        let cat = repo();
        let v = &cat.claim("RP2350#io-supply").unwrap().values;
        let ceiling = cat.limits.as_ref().unwrap().pico_3v3.max_volts.get();
        assert_eq!(v["max_io_supply_volts"], 3.63);
        assert_eq!(v["absolute_max_io_supply_volts"], 3.63);
        assert!((v["max_io_supply_volts"] - ceiling - 0.230).abs() < 1e-9);
    }

    #[test]
    fn the_dps_input_is_above_the_ceiling_it_would_have_to_hold() {
        let cat = repo();
        assert!(dps_floor(&cat) > cat.limits.as_ref().unwrap().supply.max_volts.get());
    }

    #[test]
    fn a_claim_keeps_its_shape() {
        let refused = |claims: &str, because: &str| {
            let err = Catalogue::from_sources(&base(), &[], &[build("probe", 1, claims)])
                .err()
                .unwrap_or_default();
            assert!(err.contains(because), "{because}: {err}");
        };
        let claim = |body: &str| format!("[[claim]]\n{body}\n");
        refused(&claim("id = \"A b\"\nsays = \"x\""), "lowercase letters");
        refused(&claim("id = \"\"\nsays = \"x\""), "lowercase letters");
        refused(
            &format!(
                "{}{}",
                claim("id = \"a\"\nsays = \"x\""),
                claim("id = \"a\"\nsays = \"y\"")
            ),
            "claim id a is used twice",
        );
        refused(&claim("id = \"a\"\nsays = \"\""), "empty string");
        refused(
            &claim("id = \"a\"\nsays = \"x\"\ntest = \"\""),
            "empty string",
        );
        refused(
            &claim("id = \"a\"\nsays = \"x\"\nvalues = { min = 6.0 }"),
            "must end in its unit",
        );
        refused(
            &claim("id = \"a\"\nsays = \"x\"\nvalues = { min_furlongs = 6.0 }"),
            "must end in its unit",
        );
        refused(
            &claim("id = \"a\"\nsays = \"x\"\nvalues = { min_volts = inf }"),
            "is inf",
        );
        for key in ["_volts", "min__volts", "1_volts", "Min_volts"] {
            refused(
                &claim(&format!(
                    "id = \"a\"\nsays = \"x\"\nvalues = {{ {key} = 1 }}"
                )),
                "must end in its unit",
            );
        }
        let part = format!("{PART}{}", claim("id = \"A\"\nsays = \"x\""));
        let err = Catalogue::from_sources(&base(), &[src("parts/rp2350.toml", &part)], &[])
            .err()
            .unwrap_or_default();
        assert!(
            err.contains("lowercase letters"),
            "a part's claims are checked too: {err}"
        );
        let ok = claim(
            "id = \"input-range\"\nsays = \"x\"\nvalues = { min_volts = 6, input_ratio = 1.1 }",
        );
        assert!(Catalogue::from_sources(&base(), &[], &[build("probe", 1, &ok)]).is_ok());
    }

    #[test]
    fn every_table_refuses_a_key_it_does_not_know() {
        let refused = |parts: &[Source], builds: &[Source]| {
            let err = Catalogue::from_sources(&base(), parts, builds)
                .err()
                .unwrap_or_default();
            assert!(err.contains("unknown field `extra`"), "{err}");
        };
        refused(
            &[src("parts/rp2350.toml", &format!("extra = 1\n{PART}"))],
            &[],
        );
        for base in [
            "extra = 1\n",
            "[[entry]]\nextra = 1\nid = \"a\"\nassumes = \"x\"\n",
        ] {
            let err = Catalogue::from_sources(&src(TRUSTED_BASE, base), &[], &[])
                .err()
                .unwrap_or_default();
            assert!(err.contains("unknown field `extra`"), "{err}");
        }
        let part_claim = format!("{PART}[[claim]]\nextra = 1\nid = \"a\"\nsays = \"s\"\n");
        refused(&[src("parts/rp2350.toml", &part_claim)], &[]);
        let firmware = "name = \"f\"\nlicense = \"MIT\"\nsource = \"s\"\nrelease = \"r\"\nfile = \"f\"\nsha256 = \"0\"\n";
        for table in [
            "extra = 1\n".to_string(),
            "[[line]]\nextra = 1\ncommodity = \"wire\"\nclass = \"W\"\nqty = 1\n".into(),
            "[[uses]]\nextra = 1\nbuild = \"b\"\nversion = 1\n".into(),
            format!("[firmware]\nextra = 1\n{firmware}"),
            "[[pin]]\nextra = 1\nname = \"p\"\nboard_pin = 1\nnet = \"n\"\nrequired = true\n"
                .into(),
            "[[step]]\nextra = 1\ndo = \"d\"\n".into(),
            "[[claim]]\nextra = 1\nid = \"a\"\nsays = \"s\"\n".into(),
        ] {
            refused(&[], &[build("probe", 1, &table)]);
        }
    }

    #[test]
    fn an_unrecorded_part_is_refused() {
        let b = build(
            "probe",
            1,
            "[[line]]\npart = \"RP9999\"\nclass = \"U\"\nqty = 1\n",
        );
        let err = Catalogue::from_sources(&base(), &[src("parts/rp2350.toml", PART)], &[b])
            .err()
            .unwrap();
        assert!(err.contains("RP9999"), "{err}");
    }

    #[test]
    fn a_line_gives_its_class_by_letter() {
        let line = |class: &str| format!("[[line]]\ncommodity = \"wire\"\n{class}qty = 1\n");
        for c in Class::ALL {
            let b = build("probe", 1, &line(&format!("class = \"{}\"\n", c.as_str())));
            let cat = Catalogue::from_sources(&base(), &[], &[b]).unwrap();
            assert_eq!(cat.builds["probe"][0].line[0].class, c);
        }
        for (class, why) in [
            ("", "missing field `class`"),
            ("class = \"Z\"\n", "unknown variant `Z`"),
            ("class = \"r\"\n", "unknown variant `r`"),
        ] {
            let b = build("probe", 1, &line(class));
            let err = Catalogue::from_sources(&base(), &[], &[b]).err().unwrap();
            assert!(err.contains(why), "{err}");
        }
    }

    #[test]
    fn one_thing_has_one_class() {
        let line =
            |what: &str, class: &str| format!("[[line]]\n{what}\nclass = \"{class}\"\nqty = 1\n\n");
        let ina239 = "part = \"INA239\"\nkind = \"chip\"\nis = \"power monitor\"\n";
        let pair = |a: String, b: String| {
            Catalogue::from_sources(
                &base(),
                &[
                    src("parts/rp2350.toml", PART),
                    src("parts/ina239.toml", ina239),
                ],
                &[build("probe", 1, &a), build("rig", 1, &b)],
            )
        };
        let board = "part = \"RP2350\"\nform = \"board\"";
        let chip = "part = \"RP2350\"\nform = \"chip\"";
        let wire = "commodity = \"wire\"";
        // One class each, in one build or two; a part in two forms is two things, and so are two
        // parts in one form, and two commodities.
        assert!(pair(line(board, "A"), line(board, "A")).is_ok());
        assert!(pair(line(board, "A") + &line(chip, "U"), line(wire, "W")).is_ok());
        let other_board = "part = \"INA239\"\nform = \"board\"";
        assert!(pair(line(board, "A"), line(other_board, "U")).is_ok());
        assert!(pair(line(wire, "W"), line("commodity = \"glue\"", "MP")).is_ok());
        assert!(
            pair(
                line(wire, "W") + &line("commodity = \"wire\"\nform = \"red\"", "J"),
                String::new()
            )
            .is_ok()
        );
        for (a, b, what) in [
            (line(board, "A"), line(board, "U"), "RP2350 as \"board\""),
            (line(wire, "W"), line(wire, "J"), "\"wire\""),
            (
                line(board, "A") + &line(board, "U"),
                String::new(),
                "RP2350 as \"board\"",
            ),
        ] {
            let err = pair(a, b).err().unwrap();
            assert!(err.contains(&format!("writes {what} as class")), "{err}");
            assert!(err.contains("one thing has one class"), "{err}");
        }
        // Every version counts, so a class an older version gives holds the newer ones to it: once
        // that version is published, and frozen, the thing's class is settled.
        let err = Catalogue::from_sources(
            &base(),
            &[src("parts/rp2350.toml", PART)],
            &[
                build("probe", 1, &line(board, "A")),
                build("probe", 2, &line(board, "U")),
            ],
        )
        .err()
        .unwrap();
        assert!(
            err.contains(
                "probe v2: writes RP2350 as \"board\" as class U, and probe v1 as class A"
            ),
            "{err}"
        );
    }

    #[test]
    fn a_file_must_sit_at_its_version() {
        let mut b = build("probe", 1, "");
        b.path = "builds/probe/v2.toml".into();
        assert!(Catalogue::from_sources(&base(), &[], &[b]).is_err());
    }

    #[test]
    fn versions_have_no_gaps() {
        let err = Catalogue::from_sources(
            &base(),
            &[],
            &[build("probe", 1, ""), build("probe", 3, "")],
        )
        .err()
        .unwrap();
        assert!(err.contains("v2 is missing"), "{err}");
    }

    #[test]
    fn a_uses_loop_is_refused() {
        let a = build("a", 1, "[[uses]]\nbuild = \"b\"\nversion = 1\n");
        let b = build("b", 1, "[[uses]]\nbuild = \"a\"\nversion = 1\n");
        let err = Catalogue::from_sources(&base(), &[], &[a, b])
            .err()
            .unwrap();
        assert!(err.contains("uses loop"), "{err}");
    }

    /// A build that may never be a lab target says why, and so does every build that uses it.
    #[test]
    fn a_build_that_is_never_a_lab_target_says_why() {
        let enforcer = build("e", 1, "never_a_lab_target = \"it holds the limits\"\n");
        let bench = build("b", 1, "[[uses]]\nbuild = \"e\"\nversion = 1\n");
        let other = build("o", 1, "");
        let cat = Catalogue::from_sources(&base(), &[], &[enforcer, bench, other]).unwrap();
        for name in ["e", "b"] {
            let (b, why) = cat.never_a_lab_target(name, 1).unwrap();
            assert_eq!((b.build.as_str(), why), ("e", "it holds the limits"));
        }
        assert!(cat.never_a_lab_target("o", 1).is_none());
        for empty in ["\"\"", "\"  \""] {
            let e = build("e", 1, &format!("never_a_lab_target = {empty}\n"));
            let err = Catalogue::from_sources(&base(), &[], &[e])
                .err()
                .unwrap_or_default();
            assert!(err.contains("never_a_lab_target says why"), "{err}");
        }
    }

    #[test]
    fn uses_counts_one_unless_told() {
        let bench = build("bench", 1, "[[uses]]\nbuild = \"probe\"\nversion = 1\n");
        let cat = Catalogue::from_sources(&base(), &[], &[build("probe", 1, ""), bench]).unwrap();
        assert_eq!(cat.version("bench", 1).unwrap().uses[0].qty, 1);
    }

    #[test]
    fn using_a_missing_version_is_refused() {
        let bench = build("bench", 1, "[[uses]]\nbuild = \"probe\"\nversion = 2\n");
        assert!(Catalogue::from_sources(&base(), &[], &[build("probe", 1, ""), bench]).is_err());
    }
}
