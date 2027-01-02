//! Checks on the repo itself: the rules in docs/architecture.md that span crates. There is no
//! library here, only tests.

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use toml::{Table, Value};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn manifest(path: &Path) -> Table {
        fs::read_to_string(path).unwrap().parse().unwrap()
    }

    /// The Cargo workspaces, by directory: the repo's; project #7's, which builds with rust-sel4's
    /// compiler (riscv-computer/Cargo.toml); and the one for the Pico's RISC-V cores, in which
    /// nothing builds for a computer (pico/Cargo.toml).
    const WORKSPACES: [&str; 3] = [".", "riscv-computer", "pico"];

    /// `dir`, under the workspace `ws`, relative to the root.
    fn under(ws: &str, dir: &str) -> String {
        if ws == "." {
            dir.to_string()
        } else {
            format!("{ws}/{dir}")
        }
    }

    /// Every crate in the workspaces, as their manifests' `members` name them: a directory, or
    /// `<dir>/*` for each directory under it that has a manifest. Relative to the root.
    fn members() -> Vec<String> {
        let mut out = Vec::new();
        for ws in WORKSPACES {
            let manifest_path = root().join(under(ws, "Cargo.toml"));
            for m in manifest(&manifest_path)["workspace"]["members"]
                .as_array()
                .unwrap()
            {
                let m = m.as_str().unwrap();
                let Some(parent) = m.strip_suffix("/*") else {
                    out.push(under(ws, m));
                    continue;
                };
                let parent = under(ws, parent);
                for e in fs::read_dir(root().join(&parent)).unwrap() {
                    let name = e.unwrap().file_name().to_string_lossy().into_owned();
                    if root()
                        .join(&parent)
                        .join(&name)
                        .join("Cargo.toml")
                        .is_file()
                    {
                        out.push(format!("{parent}/{name}"));
                    }
                }
            }
        }
        out.sort();
        out
    }

    /// Each workspace's manifest and every crate's, by path.
    fn manifests() -> Vec<(String, Table)> {
        let mut out: Vec<(String, Table)> = WORKSPACES
            .iter()
            .map(|ws| {
                let at = under(ws, "Cargo.toml");
                let m = manifest(&root().join(&at));
                (at, m)
            })
            .collect();
        for m in members() {
            let path = format!("{m}/Cargo.toml");
            out.push((path.clone(), manifest(&root().join(path))));
        }
        out
    }

    /// Every dependency a manifest declares, of every kind, with its spec.
    fn dependencies(m: &Table) -> Vec<(String, Value)> {
        let mut tables: Vec<&Table> = Vec::new();
        for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
            tables.extend(m.get(kind).and_then(Value::as_table));
            if let Some(targets) = m.get("target").and_then(Value::as_table) {
                for t in targets.values().filter_map(Value::as_table) {
                    tables.extend(t.get(kind).and_then(Value::as_table));
                }
            }
        }
        if let Some(ws) = m.get("workspace").and_then(Value::as_table) {
            tables.extend(ws.get("dependencies").and_then(Value::as_table));
        }
        tables
            .into_iter()
            .flat_map(|t| t.iter().map(|(k, v)| (k.clone(), v.clone())))
            .collect()
    }

    /// The names the crate in `dir` lists under [dependencies], sorted.
    fn runtime_dependencies(dir: &str) -> Vec<String> {
        dependencies_of(dir, "dependencies")
    }

    /// The names the crate in `dir` lists under the table `kind`, sorted.
    fn dependencies_of(dir: &str, kind: &str) -> Vec<String> {
        let m = manifest(&root().join(dir).join("Cargo.toml"));
        let mut names: Vec<String> = m
            .get(kind)
            .and_then(Value::as_table)
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default();
        names.sort();
        names
    }

    /// Every Rust file of every workspace member, joined: where a named test must be defined.
    fn workspace_source() -> String {
        let mut source = String::new();
        let mut stack: Vec<PathBuf> = members().iter().map(|m| root().join(m)).collect();
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|x| x == "rs") {
                    source.push_str(&fs::read_to_string(&path).unwrap());
                }
            }
        }
        source
    }

    /// docs/fab-security.md's "Where it stands" says an item is done, or partly done, only with the
    /// tests that hold it: each such row names at least one, each named test exists, and a row not
    /// started names none.
    #[test]
    fn the_fab_security_status_names_real_tests() {
        let doc = fs::read_to_string(root().join("docs/fab-security.md")).unwrap();
        let (_, section) = doc
            .split_once("\n## Where it stands\n")
            .expect("docs/fab-security.md has a Where it stands section");
        let section = &section[..section.find("\n## ").expect("a section after it")];
        let source = workspace_source();
        let mut rows = 0;
        for line in section
            .lines()
            .filter(|l| l.starts_with("| ") && !l.starts_with("| item |"))
        {
            let cells: Vec<&str> = line.trim_matches('|').split(" | ").map(str::trim).collect();
            assert_eq!(cells.len(), 3, "{line}");
            let named: Vec<&str> = cells[2].split('`').skip(1).step_by(2).collect();
            match cells[1] {
                "done" => assert!(!named.is_empty(), "done names no test: {line}"),
                partly if partly.starts_with("partly") => {
                    assert!(!named.is_empty(), "partly done names no test: {line}")
                }
                "not started" => assert_eq!(cells[2], "—", "{line}"),
                other => panic!("status {other:?}: done, partly or not started"),
            }
            for name in named {
                assert!(
                    source.contains(&format!("fn {name}()")),
                    "docs/fab-security.md names the test {name}, which does not exist"
                );
            }
            rows += 1;
        }
        assert!(rows >= 10, "found {rows} rows");
    }

    /// docs/architecture.md names the tests that hold its rules, and the files it describes. Up to
    /// its proposal, which is about what does not exist yet, each must exist: a renamed test or a
    /// moved file fails here, not silently in the doc.
    #[test]
    fn the_architecture_doc_names_real_tests_and_files() {
        let doc = fs::read_to_string(root().join("docs/architecture.md")).unwrap();
        let (now, _) = doc
            .split_once("\n## Proposal")
            .expect("docs/architecture.md has a Proposal section");
        // Fenced blocks (the diagram) are not prose, and their ``` would pair with the wrong `.
        let mut fenced = false;
        let now: String = now
            .lines()
            .filter(|line| {
                if line.starts_with("```") {
                    fenced = !fenced;
                    return false;
                }
                !fenced
            })
            .collect::<Vec<_>>()
            .join("\n");
        let source = workspace_source();
        let gateware = gateware_tests();
        let (mut tests, mut paths) = (0, 0);
        for (i, token) in now.split('`').enumerate() {
            if i % 2 == 0 {
                continue;
            }
            let is_name = token.matches('_').count() >= 2
                && token
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if is_name {
                tests += 1;
                assert!(
                    source.contains(&format!("fn {token}()")) || gateware.contains(token),
                    "docs/architecture.md names the test {token}, which does not exist"
                );
            } else if token.contains('<') {
                // A pattern such as `<build>/v<n>#<id>`, not a file.
            } else if token.contains('/') || token.ends_with(".toml") || token.ends_with(".md") {
                paths += 1;
                let path = root().join(token);
                let in_docs = root().join("docs").join(token);
                assert!(
                    path.exists() || in_docs.exists(),
                    "docs/architecture.md names {token}, which does not exist"
                );
            }
        }
        assert!(
            tests >= 10 && paths >= 10,
            "found {tests} tests and {paths} paths"
        );
    }

    /// docs/littlebit.md's rank sweep for layer 1 follows from its bit-accounting formula, and so
    /// does the layer-1 total bits per weight of every run in its experiments table that names its
    /// rank, E10's at its own widths, and of E3, whose binary layer has a sign per weight and an
    /// 8-bit scale per output. So does its table of E7's and E10's bits, in which E10's rank is
    /// the largest whose hidden layers hold no more bits than E7's.
    #[test]
    fn the_littlebit_bit_counts_follow_from_the_formula() {
        let doc = fs::read_to_string(root().join("docs/littlebit.md")).unwrap();
        assert!(
            doc.contains("`the_littlebit_bit_counts_follow_from_the_formula`"),
            "docs/littlebit.md names the test that holds its table"
        );
        let rows = |header: &str| -> Vec<Vec<String>> {
            let start = doc
                .find(header)
                .unwrap_or_else(|| panic!("docs/littlebit.md has a table headed {header}"));
            doc[start..]
                .lines()
                .skip(2)
                .take_while(|line| line.starts_with('|'))
                .map(|line| {
                    let cells = line.trim().trim_matches('|').split('|');
                    cells.map(|cell| cell.trim().to_string()).collect()
                })
                .collect()
        };
        // Layer 1 is 784 -> 256, with 8-bit scales.
        let (inputs, outputs) = (784.0, 256.0);
        let weights = inputs * outputs;
        let total = |r: f64| (r * (inputs + outputs) + 8.0 * (inputs + outputs + r)) / weights;
        let sweep = rows("| rank r | sign bits | sign bpw | total bpw, 8-bit scales |");
        for row in &sweep {
            let r: f64 = row[0].parse().unwrap();
            let signs = r * (inputs + outputs);
            assert_eq!(
                row[1].replace(',', ""),
                format!("{signs}"),
                "sign bits at r = {r}"
            );
            let sign_bpw = format!("{:.3}", signs / weights);
            assert_eq!(row[2], sign_bpw, "sign bpw at r = {r}");
            assert_eq!(row[3], format!("{:.3}", total(r)), "total bpw at r = {r}");
        }
        assert_eq!(sweep.len(), 5, "the sweep's ranks are 4, 8, 16, 32 and 64");
        let table = rows("| run | model");
        // E3's binary layer: a sign per weight and an 8-bit scale per output.
        let binary = table
            .iter()
            .find(|row| row[1].starts_with("binary dense, one scale per output"))
            .expect("the experiments table has E3, binary dense");
        assert_eq!(
            binary[3],
            format!("{:.3}", (weights + 8.0 * outputs) / weights),
            "E3's layer-1 total bpw"
        );
        let number = |text: &str| -> f64 {
            let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
            digits.parse().unwrap()
        };
        let mut runs = 0;
        for row in table {
            let Some(rest) = row[1].split("r = ").nth(1) else {
                continue;
            };
            // A run of another shape names it, as E10's "784 → 1024 → 512 → 10": its layer 1 is
            // 784 -> 1024.
            let outputs = row[1].split("784 → ").nth(1).map_or(outputs, number);
            let r = number(rest);
            let bpw = (r * (inputs + outputs) + 8.0 * (inputs + outputs + r)) / (inputs * outputs);
            assert_eq!(
                row[3],
                format!("{bpw:.3}"),
                "{}'s layer-1 total bpw",
                row[0]
            );
            runs += 1;
        }
        assert_eq!(runs, 9, "E4 to E12 name their rank");

        // E10's budget: each row's sign bits, 8-bit scales and their sum over the two hidden
        // layers, and the output layer's int8 weights, follow from its widths and rank.
        let budget = rows("| run | widths | r | sign bits |");
        for row in &budget {
            let widths: Vec<f64> = row[1].split(" → ").map(number).collect();
            let r = number(&row[2]);
            let hidden = [(widths[0], widths[1]), (widths[1], widths[2])];
            let signs: f64 = hidden.iter().map(|(i, o)| r * (i + o)).sum();
            let scales: f64 = hidden.iter().map(|(i, o)| 8.0 * (i + o + r)).sum();
            let output = 8.0 * widths[2] * widths[3];
            let want = [signs, scales, signs + scales, output].map(|n| format!("{n}"));
            let got = [3, 4, 5, 6].map(|k| row[k].replace(',', ""));
            assert_eq!(got, want, "{}'s bits", row[0]);
        }
        let names: Vec<&str> = budget.iter().map(|row| row[0].as_str()).collect();
        assert_eq!(names, ["E7", "E10", "E10's shape at r = 10"]);
        let total = |k: usize| number(&budget[k][5].replace(',', ""));
        assert!(
            total(1) <= total(0) && total(2) > total(0),
            "E10's r = 9 is the largest that fits E7's bits"
        );
    }

    /// docs/fab.md's "Resolution: one formula" works each row's k₁ out of its table as
    /// CD · NA / λ, given to two places, and a CD given as "≤" gives a k₁ that is "≤" too. Every
    /// row says what its CD is, and none is under ASML's limit of 0.25 but a row of one line's
    /// width. Rows may be added. The figures its levers take from the table are the table's:
    /// Hacker Fab's λ, NA and k₁, which is twice its paper's Rayleigh factor; the highest ASML k₁;
    /// and the XT:400M's λ. The wider objective's CD and share of the depth of focus follow from
    /// the two equations.
    #[test]
    fn the_fab_spec_s_k1_is_worked_out_from_its_rows() {
        let doc = fs::read_to_string(root().join("docs/fab.md")).unwrap();
        assert!(
            doc.contains("`the_fab_spec_s_k1_is_worked_out_from_its_rows`"),
            "docs/fab.md names the test that holds its table"
        );
        let (_, section) = doc
            .split_once("\n## Resolution: one formula\n")
            .expect("docs/fab.md has its resolution section");
        let section = &section[..section.find("\n## ").unwrap_or(section.len())];
        let start = section
            .find("| tool | λ | NA | CD | k₁ | CD is |")
            .expect("the section has its table");
        let rows: Vec<Vec<&str>> = section[start..]
            .lines()
            .skip(2)
            .take_while(|line| line.starts_with('|'))
            .map(|line| {
                line.trim()
                    .trim_matches('|')
                    .split('|')
                    .map(str::trim)
                    .collect()
            })
            .collect();
        // "410 nm", "2 µm" or "≤ 350 nm": whether it is a bound, and the length in metres.
        let length = |cell: &str| -> (bool, f64) {
            let (bound, rest) = match cell.strip_prefix("≤ ") {
                Some(rest) => (true, rest),
                None => (false, cell),
            };
            let (number, unit) = rest
                .split_once(' ')
                .unwrap_or_else(|| panic!("{cell} has a unit"));
            let scale = match unit {
                "nm" => 1e-9,
                "µm" => 1e-6,
                _ => panic!("{cell}'s unit is nm or µm"),
            };
            (bound, number.parse::<f64>().unwrap() * scale)
        };
        // A figure given to two places is the sum's, rounded either way at a tie.
        let to_two_places = |given: f64, worked: f64| (given - worked).abs() <= 0.005 + 1e-9;
        let mut asml = Vec::new();
        for row in &rows {
            let tool = row[0];
            let (lambda_bound, lambda) = length(row[1]);
            assert!(!lambda_bound, "{tool}'s λ is a value, not a bound");
            let na: f64 = row[2].parse().unwrap();
            let (bound, cd) = length(row[3]);
            let k1 = cd * na / lambda;
            let given = match row[4].strip_prefix("≤ ") {
                Some(rest) => {
                    assert!(bound, "{tool}'s k₁ is a bound only when its CD is");
                    rest
                }
                None => {
                    assert!(!bound, "{tool}'s CD is a bound, so its k₁ is one too");
                    row[4]
                }
            };
            assert_eq!(
                given.split_once('.').map(|(_, places)| places.len()),
                Some(2),
                "{tool}'s k₁ is given to two places"
            );
            let given: f64 = given.parse().unwrap();
            assert!(
                to_two_places(given, k1),
                "{tool}'s k₁ is {k1:.4}, given as {given}"
            );
            assert!(!row[5].is_empty(), "{tool}'s row says what its CD is");
            if !row[5].starts_with("one line's width") {
                assert!(
                    k1 >= 0.25,
                    "{tool}'s k₁ is {k1:.4}, under ASML's limit of 0.25"
                );
            }
            if tool.starts_with("ASML ") {
                asml.push(given);
            }
        }
        let row = |name: &str| {
            rows.iter()
                .find(|row| row[0] == name)
                .unwrap_or_else(|| panic!("the table has {name}"))
        };
        let text = section.split_whitespace().collect::<Vec<_>>().join(" ");

        // Lever 1: Hacker Fab's light, NA and k₁, twice its paper's Rayleigh factor.
        let hacker_fab = row("Hacker Fab's stepper");
        let (na, k1): (f64, f64) = (
            hacker_fab[2].parse().unwrap(),
            hacker_fab[4].parse().unwrap(),
        );
        assert!(
            text.contains(&format!(
                "its {} light and {} NA",
                hacker_fab[1], hacker_fab[2]
            )),
            "lever 1 gives Hacker Fab's λ and NA"
        );
        assert!(text.contains(&format!("a k₁ of {}, where", hacker_fab[4])));
        let (_, rest) = text
            .split_once("Equation 1, CD = ")
            .expect("lever 1 gives its paper's equation");
        let rayleigh: f64 = rest.split(' ').next().unwrap().parse().unwrap();
        assert!(text.contains("prints at twice what its optics resolve"));
        assert!(
            (k1 / rayleigh - 2.0).abs() < 0.05,
            "Hacker Fab's k₁, {k1}, is twice its paper's {rayleigh}"
        );
        let highest = asml.iter().cloned().fold(0.0, f64::max);
        assert!(
            text.contains(&format!(
                "every ASML tool in the table is at {highest:.2} or below"
            )),
            "the highest ASML k₁ in the table is {highest:.2}"
        );
        // Lever 3 names the XT:400M's light.
        let light = row("ASML TWINSCAN XT:400M")[1];
        assert!(text.contains(&format!("The XT:400M's {light} comes")));

        // Lever 2: "At Hacker Fab's 410 nm and its k₁ of 1.22, an objective of NA 0.4 would give
        // 1.25 µm, and keep (0.25 / 0.4)² = 0.39 of the depth of focus": its numbers, in order.
        let (_, sum) = text
            .split_once("At Hacker Fab's ")
            .expect("lever 2 gives its sum");
        let sum = &sum[..sum
            .find(" of the depth of focus")
            .expect("lever 2's sum ends at the depth of focus")];
        let numbers: Vec<f64> = sum
            .split(|c: char| !(c.is_ascii_digit() || c == '.'))
            .map(|s| s.trim_end_matches('.'))
            .filter(|s| !s.is_empty())
            .map(|s| s.parse().unwrap())
            .collect();
        let [at, sum_k1, wide, cd, from, to, share] = numbers[..] else {
            panic!("lever 2's sum has seven numbers: {numbers:?}");
        };
        assert_eq!(
            format!("{at} nm"),
            hacker_fab[1],
            "the sum is on Hacker Fab's light"
        );
        assert_eq!(sum_k1, k1, "at Hacker Fab's k₁");
        assert_eq!(
            (from, to),
            (na, wide),
            "from Hacker Fab's NA to the wider objective's"
        );
        assert!(sum.contains(" µm, and keep "), "its CD is in µm");
        assert!(
            to_two_places(cd, sum_k1 * at / wide / 1000.0),
            "its CD in µm is {cd}"
        );
        assert!(
            to_two_places(share, (from / to).powi(2)),
            "its share of the depth of focus"
        );
    }

    /// docs/fab.md's "A perfect lens, simulated" gives what a perfect lens images in focus, in
    /// light of one wavelength whose intensities add: the contrast, (brightest − darkest) /
    /// (brightest + darkest), of equal lines and spaces one and two of Toronto's mirrors wide
    /// (0.54 and 1.08 µm), and the peak of a lone square one and two mirrors on a side. Each is
    /// given at Hacker Fab's λ, with Toronto's in brackets, both read from the table, and the
    /// lines also through lever 2's wider objective. Worked out again here from the incoherent
    /// transfer function of a clear circular pupil, they are the doc's figures to two places.
    /// highuvlith's fork (via-balaena/highuvlith at 88b5a455) asserts some of them to 1e-4: the
    /// lines at 410 nm through both objectives (`an_objective_of_na_0_4`), and the squares at both
    /// wavelengths (`a_square_of_one_mirror_stays_below_half_brightness`), on a field 8.64 µm
    /// across, which its FFT repeats. Each worked out here is within 1e-4 of the fork's, and a lone
    /// square's peak is within 5e-4 of one on the fork's field. Endless lines one to four mirrors
    /// wide, at Toronto's λ, come out under the percentages of Toronto's figure, by as few and as
    /// many points as the text says.
    #[test]
    fn the_fab_spec_s_perfect_lens_figures_are_worked_out_again() {
        use std::f64::consts::PI;
        let doc = fs::read_to_string(root().join("docs/fab.md")).unwrap();
        let (_, section) = doc
            .split_once("\n## Resolution: one formula\n")
            .expect("docs/fab.md has its resolution section");
        let section = &section[..section.find("\n## ").unwrap_or(section.len())];
        let text = section.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            text.contains("`the_fab_spec_s_perfect_lens_figures_are_worked_out_again`"),
            "docs/fab.md names the test that holds its perfect lens's figures"
        );
        // The two steppers' λ and NA, from their rows of the table.
        let row = |tool: &str| -> (String, f64) {
            let line = section
                .lines()
                .find(|line| line.starts_with(&format!("| {tool} |")))
                .unwrap_or_else(|| panic!("the table has {tool}"));
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            (cells[1].to_string(), cells[2].parse().unwrap())
        };
        let (hacker_fab, na) = row("Hacker Fab's stepper");
        let (toronto, toronto_na) = row("Toronto Hacker Fab's stepper");
        assert_eq!(na, toronto_na, "the two steppers' objectives have one NA");
        let microns = |cell: &str| -> f64 {
            let number = cell
                .strip_suffix(" nm")
                .unwrap_or_else(|| panic!("{cell} is in nm"));
            number.parse::<f64>().unwrap() / 1000.0
        };
        let (at, bracketed) = (microns(&hacker_fab), microns(&toronto));
        assert_eq!(
            (at, bracketed),
            (0.410, 0.400),
            "the fork's tests are at 410 and 400 nm"
        );
        assert!(text.contains(&format!("The lens is perfect, of NA {na} and in focus;")));
        assert!(text.contains(&format!(
            "each figure is at Hacker Fab's {hacker_fab}, with Toronto's {toronto} in brackets"
        )));
        // Lever 2's wider objective.
        let (_, rest) = text
            .split_once("an objective of NA ")
            .expect("lever 2 names its wider objective");
        let wide: f64 = rest.split(' ').next().unwrap().parse().unwrap();

        // The incoherent transfer function of a clear circular pupil, at nu times its cutoff.
        let mtf = |nu: f64| {
            if nu >= 1.0 {
                0.0
            } else {
                2.0 / PI * (nu.acos() - nu * (1.0 - nu * nu).sqrt())
            }
        };
        let sinc = |u: f64| if u == 0.0 { 1.0 } else { u.sin() / u };

        // Lines and spaces of width w (µm), a line centred at x = 0: 1/2, plus for each odd order
        // q, 2·sin(πq/2)/(πq)·MTF·cos(πqx/w); the even orders vanish. Its contrast, over one
        // period sampled at 20 000 points.
        let contrast = |w: f64, na: f64, lambda: f64| {
            let cutoff = 2.0 * na / lambda;
            let image = |x: f64| {
                0.5 + (1u32..)
                    .step_by(2)
                    .map(f64::from)
                    .take_while(|q| q / (2.0 * w) < cutoff)
                    .map(|q| {
                        2.0 * (PI * q / 2.0).sin() / (PI * q)
                            * mtf(q / (2.0 * w) / cutoff)
                            * (PI * q * x / w).cos()
                    })
                    .sum::<f64>()
            };
            let n = 20_000;
            let samples: Vec<f64> = (0..n)
                .map(|i| image(2.0 * w * f64::from(i) / f64::from(n)))
                .collect();
            let hi = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let lo = samples.iter().copied().fold(f64::INFINITY, f64::min);
            (hi - lo) / (hi + lo)
        };
        let mirror = 0.54;
        let [one, two, one_wide, two_wide] = [
            (1.0, na, 0.1739),
            (2.0, na, 0.6729),
            (1.0, wide, 0.5339),
            (2.0, wide, 0.8169),
        ]
        .map(|(k, na, fork)| {
            let worked = contrast(k * mirror, na, at);
            assert!(
                (worked - fork).abs() < 1e-4,
                "lines of {k} mirrors through NA {na}: {worked:.4}, the fork's {fork}"
            );
            worked
        });
        let [one_b, two_b] = [1.0, 2.0].map(|k| contrast(k * mirror, na, bracketed));
        assert!(
            text.contains(&format!(
                "0.54 µm wide, one of Toronto's mirrors, reach a contrast, (brightest − darkest) / \
                 (brightest + darkest), of {one:.2} ({one_b:.2}), and 1.08 µm wide reach \
                 {two:.2} ({two_b:.2})."
            )),
            "the lines' contrasts are {one:.2} ({one_b:.2}) and {two:.2} ({two_b:.2})"
        );
        assert!(
            text.contains(&format!(
                "Through an objective of NA {wide} (lever 2), they would reach {one_wide:.2} and \
                 {two_wide:.2} at {hacker_fab}."
            )),
            "through NA {wide}, {one_wide:.2} and {two_wide:.2}"
        );

        // Toronto's figure, in percent, at its λ; endless lines come out under each.
        let (_, rest) = text
            .split_once("gives lines 1 to 4 mirrors wide contrasts of ")
            .expect("the text gives Toronto's figure");
        let (figure, rest) = rest.split_once(" % at ").expect("in percent");
        assert!(rest.starts_with(&format!("{toronto};")), "at Toronto's λ");
        let figure: Vec<f64> = figure
            .split([',', ' '])
            .filter(|s| !s.is_empty() && *s != "and")
            .map(|s| s.parse().unwrap())
            .collect();
        assert_eq!(figure.len(), 4, "{figure:?}");
        // How far under, in points: all of them, the least and the most given to a tenth.
        let under: Vec<f64> = (1u32..)
            .zip(&figure)
            .map(|(k, percent)| percent - 100.0 * contrast(f64::from(k) * mirror, na, bracketed))
            .collect();
        assert!(under.iter().all(|&points| points > 0.0), "{under:?}");
        let least = under.iter().copied().fold(f64::INFINITY, f64::min);
        let most = under.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        assert!(
            text.contains(&format!(
                "endless lines, as above, come out {least:.1} to {most:.1} points under these."
            )),
            "endless lines come out {under:?} points under Toronto's figure"
        );

        // A square of side a, centred at 0, peaks at its centre: a² times the integral of
        // MTF·sinc(π·fx·a)·sinc(π·fy·a) over the frequencies the pupil passes, where the clear
        // field is 1. Alone, by the midpoint rule on 200 × 200 cells of one quadrant. On the
        // fork's field, 256 pixels of 33.75 nm, which its FFT repeats, the integral is a sum over
        // that field's frequencies, m/L and n/L.
        let alone = |a: f64, lambda: f64| {
            let cutoff = 2.0 * na / lambda;
            let cells = 200;
            let h = cutoff / f64::from(cells);
            let mut sum = 0.0;
            for i in 0..cells {
                let fx = (f64::from(i) + 0.5) * h;
                for j in 0..cells {
                    let fy = (f64::from(j) + 0.5) * h;
                    let f = fx.hypot(fy);
                    if f < cutoff {
                        sum += mtf(f / cutoff) * sinc(PI * fx * a) * sinc(PI * fy * a);
                    }
                }
            }
            4.0 * a * a * sum * h * h
        };
        let repeated = |a: f64, lambda: f64| {
            let cutoff = 2.0 * na / lambda;
            let field = 256.0 * 0.03375;
            let orders: i32 = 11;
            assert!(
                f64::from(orders) / field >= cutoff,
                "the sum reaches the cutoff"
            );
            let mut sum = 0.0;
            for m in -orders..=orders {
                for n in -orders..=orders {
                    let (fx, fy) = (f64::from(m) / field, f64::from(n) / field);
                    let f = fx.hypot(fy);
                    if f < cutoff {
                        sum += mtf(f / cutoff) * sinc(PI * fx * a) * sinc(PI * fy * a);
                    }
                }
            }
            a * a * sum / (field * field)
        };
        let [square_one, square_two, square_one_b, square_two_b] = [
            (1.0, at, 0.2859),
            (2.0, at, 0.7031),
            (1.0, bracketed, 0.2977),
            (2.0, bracketed, 0.7166),
        ]
        .map(|(k, lambda, fork)| {
            let a = k * mirror;
            let (lone, on_the_field) = (alone(a, lambda), repeated(a, lambda));
            assert!(
                (on_the_field - fork).abs() < 1e-4,
                "a square {a} µm on a side at {lambda} µm, on the fork's field: \
                 {on_the_field:.4}, the fork's {fork}"
            );
            assert!(
                (lone - on_the_field).abs() < 5e-4,
                "a square {a} µm on a side at {lambda} µm: {lone:.5} alone, {on_the_field:.5} on \
                 the fork's field"
            );
            lone
        });
        assert!(
            square_one < 0.5 && square_two > 0.5 && square_one_b < 0.5 && square_two_b > 0.5,
            "half brightness parts them"
        );
        assert!(
            text.contains(&format!(
                "A lone square one mirror on a side peaks at {square_one:.2} ({square_one_b:.2}) \
                 of full brightness, under the half"
            )),
            "a square of one mirror peaks at {square_one:.2} ({square_one_b:.2})"
        );
        assert!(
            text.contains(&format!(
                "and a square two mirrors on a side at {square_two:.2} ({square_two_b:.2})."
            )),
            "a square of two mirrors peaks at {square_two:.2} ({square_two_b:.2})"
        );
    }

    /// docs/littlebit.md's table of Clean Up's policy follows from its shapes: a layer's weights
    /// are kernel x kernel x channels in x channels out, its multiply-accumulates are its weights
    /// times the positions it runs at, and the totals are the sums. So do the shares, the ratio to
    /// the MNIST network and the two sign bit rates its text gives.
    #[test]
    fn the_clean_up_policy_counts_follow_from_its_shapes() {
        let doc = fs::read_to_string(root().join("docs/littlebit.md")).unwrap();
        let header = "| layer | kernel | channels in | channels out | positions | weights | MACs per decision |";
        let start = doc
            .find(header)
            .expect("docs/littlebit.md has Clean Up's table");
        let rows: Vec<Vec<String>> = doc[start..]
            .lines()
            .skip(2)
            .take_while(|line| line.starts_with('|'))
            .map(|line| {
                let cells = line.trim().trim_matches('|').split('|');
                cells.map(|c| c.trim().replace(',', "")).collect()
            })
            .collect();
        let n = |s: &str| -> u64 { s.parse().unwrap_or_else(|_| panic!("{s:?} is not a count")) };
        let (mut weights, mut macs, mut conv_weights, mut conv_macs) = (0, 0, 0, 0);
        let (total, layers) = rows.split_last().unwrap();
        for row in layers {
            let (k, _) = row[1].split_once(" × ").unwrap();
            let w = n(k) * n(k) * n(&row[2]) * n(&row[3]);
            assert_eq!(n(&row[5]), w, "{}'s weights", row[0]);
            assert_eq!(
                n(&row[6]),
                w * n(&row[4]),
                "{}'s multiply-accumulates",
                row[0]
            );
            weights += w;
            macs += w * n(&row[4]);
            if row[0].starts_with("conv") {
                conv_weights += w;
                conv_macs += w * n(&row[4]);
            }
        }
        assert_eq!(total[0], "total");
        assert_eq!((n(&total[5]), n(&total[6])), (weights, macs));
        // "286,112 for the policy alone", as "What it is for" counted it, less its biases.
        assert_eq!(weights, 286_112);
        let percent = |a: u64, b: u64| (100 * a + b / 2) / b;
        let mnist = 234_752;
        let sign_bpw = |r: f64, i: f64, o: f64| format!("{:.3}", r * (i + o) / (i * o));
        for said in [
            format!(
                "They hold {} % of the weights",
                percent(conv_weights, weights)
            ),
            format!("do {} % of the\n  arithmetic", percent(conv_macs, macs)),
            format!("about {} times the MNIST", (macs + mnist / 2) / mnist),
            format!("would be {}, against", sign_bpw(16.0, 475.0, 32.0)),
            format!("{} at r = 16.", sign_bpw(16.0, 3872.0, 64.0)),
        ] {
            assert!(doc.contains(&said), "docs/littlebit.md lacks {said:?}");
        }
    }

    /// The script of the Quality Gate's step `name`, less its fetch.
    fn gate_step(name: &str) -> String {
        let workflow =
            fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        let (_, step) = workflow
            .split_once(&format!("- name: {name}\n"))
            .unwrap_or_else(|| panic!("the Quality Gate has no step {name:?}"));
        let indent = " ".repeat(10);
        let script: Vec<&str> = step
            .lines()
            .skip_while(|l| l.trim() != "run: |")
            .skip(1)
            .take_while(|l| l.starts_with(&indent) || l.trim().is_empty())
            .map(|l| l.get(indent.len()..).unwrap_or_default())
            .filter(|l| !l.starts_with("git fetch"))
            .collect();
        assert!(script.len() > 3, "{script:?}");
        script.join("\n")
    }

    /// A scratch git repo to run a step of the Quality Gate in, as GitHub runs the gate's steps:
    /// by `bash -e` (each step's log says `shell: /usr/bin/bash -e {0}`), with main as the base.
    struct Scratch {
        dir: PathBuf,
        script: String,
    }

    impl Scratch {
        fn new(test: &str, step: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("tentzhen-step-{}-{test}", std::process::id()));
            if dir.exists() {
                fs::remove_dir_all(&dir).unwrap();
            }
            fs::create_dir_all(&dir).unwrap();
            let repo = Scratch {
                dir,
                script: gate_step(step),
            };
            repo.git(&["init", "-q", "-b", "main"]);
            repo.write("lab/limits.toml", "limits");
            repo.commit("main");
            repo
        }

        /// Runs git in the scratch repo, apart from the machine's config. Git for Windows turns
        /// `core.autocrlf` on, so undoing a change would check a file out with CRLF.
        fn git(&self, args: &[&str]) {
            let ok = Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t"])
                .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
                .args(args)
                .current_dir(&self.dir)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {args:?}");
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.dir.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn remove(&self, path: &str) {
            fs::remove_file(self.dir.join(path)).unwrap();
        }

        /// Commits everything to main.
        fn commit(&self, message: &str) {
            self.git(&["add", "-A"]);
            self.git(&["commit", "-q", "--no-verify", "-m", message]);
        }

        /// Whether the step passes with `change` made to the working tree, which is then undone.
        /// The script, with `BASE`, goes to bash on its standard input. On Windows the first
        /// `bash` can be WSL's, in System32, which parses a `-c` script once more before bash
        /// runs it (`$BASE` and `$f` come out empty) and passes on only the variables `WSLENV`
        /// names.
        fn passes(&self, change: impl FnOnce(&Self)) -> bool {
            change(self);
            let mut bash = Command::new("bash")
                .arg("-e")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .current_dir(&self.dir)
                .spawn()
                .unwrap();
            let script = format!("BASE=main\n{}\n", self.script);
            let mut stdin = bash.stdin.take().unwrap();
            stdin.write_all(script.as_bytes()).unwrap();
            drop(stdin);
            let ok = bash.wait_with_output().unwrap().status.success();
            self.git(&["checkout", "-q", "--", "."]);
            self.git(&["clean", "-q", "-f", "-d"]);
            ok
        }

        /// What the step "Which steps this run needs" says, on a run of `event` against `base`, of
        /// a pull request that makes `edits` (a file's new text, or None to remove it), committed
        /// on a branch off main as GitHub's checkout has it: whether the cocotb tests run and
        /// whether project #7's QEMU tests do, or None when the step fails. The step's output file
        /// is named relative to the scratch repo, so WSL's bash finds it too.
        fn plan(&self, event: &str, base: &str, edits: &[(&str, Option<&str>)]) -> Option<Plan> {
            self.git(&["switch", "-q", "-c", "pr"]);
            for (path, text) in edits {
                match text {
                    Some(text) => self.write(path, text),
                    None => self.remove(path),
                }
            }
            self.git(&["add", "-A"]);
            self.git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", "pr"]);
            let name = format!("{}.out", self.dir.file_name().unwrap().to_str().unwrap());
            let out = self.dir.with_file_name(&name);
            let _ = fs::remove_file(&out);
            let mut bash = Command::new("bash")
                .arg("-e")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .current_dir(&self.dir)
                .spawn()
                .unwrap();
            let script = format!(
                "BASE={base}\nEVENT={event}\nGITHUB_OUTPUT=../{name}\n{}\n",
                self.script
            );
            let mut stdin = bash.stdin.take().unwrap();
            stdin.write_all(script.as_bytes()).unwrap();
            drop(stdin);
            let ok = bash.wait_with_output().unwrap().status.success();
            self.git(&["switch", "-q", "main"]);
            self.git(&["branch", "-q", "-D", "pr"]);
            let said = fs::read_to_string(&out).unwrap_or_default();
            let _ = fs::remove_file(&out);
            if !ok {
                return None;
            }
            let flag =
                |line: Option<&str>, name: &str| match line.and_then(|l| l.strip_prefix(name)) {
                    Some("=true") => true,
                    Some("=false") => false,
                    _ => panic!("the step wrote {said:?}"),
                };
            let mut lines = said.lines();
            let plan = Plan {
                cocotb: flag(lines.next(), "cocotb"),
                qemu: flag(lines.next(), "qemu"),
            };
            assert_eq!(lines.next(), None, "the step wrote {said:?}");
            Some(plan)
        }
    }

    impl Scratch {
        /// Whether the plan runs the cocotb tests ([`Scratch::plan`]).
        fn runs_cocotb(
            &self,
            event: &str,
            base: &str,
            edits: &[(&str, Option<&str>)],
        ) -> Option<bool> {
            self.plan(event, base, edits).map(|p| p.cocotb)
        }

        /// Whether the plan runs project #7's QEMU tests ([`Scratch::plan`]).
        fn runs_qemu(
            &self,
            event: &str,
            base: &str,
            edits: &[(&str, Option<&str>)],
        ) -> Option<bool> {
            self.plan(event, base, edits).map(|p| p.qemu)
        }
    }

    /// What the step "Which steps this run needs" decides.
    #[derive(Debug, PartialEq)]
    struct Plan {
        cocotb: bool,
        qemu: bool,
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    /// The Quality Gate's step "The lab log only grows", against a main that holds a day of the
    /// log: it passes what adds to the log and fails what changes it.
    #[test]
    fn the_lab_log_step_passes_only_an_append() {
        let repo = Scratch::new("log", "The lab log only grows");
        let day = "lab/log/2026-09-30.jsonl";
        assert!(
            repo.passes(|r| r.write(day, "one\n")),
            "main has no log yet"
        );
        repo.write(day, "one\ntwo\n");
        repo.commit("main with a day of the log");
        assert!(repo.passes(|_| {}), "nothing changed");
        assert!(
            repo.passes(|r| r.write(day, "one\ntwo\nthree\n")),
            "an entry added"
        );
        assert!(
            repo.passes(|r| r.write("lab/log/2026-10-01.jsonl", "a\n")),
            "a new day"
        );
        assert!(
            !repo.passes(|r| r.write(day, "one!\ntwo\n")),
            "an entry changed"
        );
        assert!(!repo.passes(|r| r.write(day, "one\n")), "an entry cut");
        assert!(!repo.passes(|r| r.write(day, "one\ntwo")), "a newline cut");
        assert!(!repo.passes(|r| r.remove(day)), "a day removed");
    }

    /// The Quality Gate's step "A measurement record never changes", against a main that holds a
    /// record: it passes a new record and fails any change to one on main.
    #[test]
    fn the_record_step_passes_only_a_new_record() {
        let repo = Scratch::new("records", "A measurement record never changes");
        let record = "lab/records/2026-09-30-draw.toml";
        assert!(
            repo.passes(|r| r.write(record, "a = 1\n")),
            "main has no records yet"
        );
        repo.write(record, "a = 1\n");
        repo.commit("main with a record");
        assert!(repo.passes(|_| {}), "nothing changed");
        assert!(
            repo.passes(|r| r.write("lab/records/2026-10-01-draw.toml", "a = 2\n")),
            "a new record"
        );
        for (changed, why) in [
            ("a = 2\n", "a value changed"),
            ("a = 1\nb = 2\n", "a line added"),
            ("a = 1", "a newline cut"),
            ("a = 1\r\n", "a line ending changed"),
        ] {
            assert!(!repo.passes(|r| r.write(record, changed)), "{why}");
        }
        assert!(!repo.passes(|r| r.remove(record)), "a record removed");
        assert!(
            !repo.passes(|r| {
                r.remove(record);
                r.write("lab/records/2026-09-30-drew.toml", "a = 1\n");
            }),
            "a record renamed"
        );
    }

    /// The Quality Gate's step "Which steps this run needs": on a pull request, the gateware's
    /// cocotb tests run when it changes a file they read, and only then; on a push to main or a
    /// run started by hand, always; and a base it can't compare with fails the step, not the
    /// tests.
    #[test]
    fn the_gate_runs_cocotb_on_a_pull_request_only_when_it_changes_what_they_read() {
        let repo = Scratch::new("plan", "Which steps this run needs");
        repo.write("gateware/sim.py", "sim\n");
        repo.write("docs/a.md", "a\n");
        repo.commit("main with gateware and a doc");
        let doc = ("docs/a.md", Some("b\n"));
        for (why, edits) in [
            ("a doc", vec![doc]),
            ("CLAUDE.md", vec![("CLAUDE.md", Some("c\n"))]),
            ("the site", vec![("site/index.html", Some("x\n"))]),
            (
                "another crate",
                vec![("crates/repo/src/lib.rs", Some("x\n"))],
            ),
            (
                "a script in a folder",
                vec![("brand/mural.py", Some("x\n"))],
            ),
            (
                "a package below the root",
                vec![("models/cleanup/__init__.py", Some(""))],
            ),
            ("nothing", vec![]),
        ] {
            assert_eq!(
                repo.runs_cocotb("pull_request", "main", &edits),
                Some(false),
                "{why}"
            );
        }
        for path in [
            "gateware/sim.py",
            "gateware/cores/new.py",
            "crates/littlebit/src/lib.rs",
            "models/littlebit/mnist.toml",
            ".github/workflows/quality-gate.yml",
            ".cargo/config.toml",
            "Cargo.toml",
            "Cargo.lock",
            "rust-toolchain.toml",
            ".gitattributes",
            "conftest.py",
            "pytest.ini",
            "pyproject.toml",
            "setup.cfg",
            "tox.ini",
            "json.py",
            "cocotb/__init__.py",
            "gateware/é b.py",
        ] {
            assert_eq!(
                repo.runs_cocotb("pull_request", "main", &[doc, (path, Some("x\n"))]),
                Some(true),
                "{path}"
            );
        }
        let moved = [("gateware/sim.py", None), ("docs/sim.py", Some("sim\n"))];
        assert_eq!(
            repo.runs_cocotb("pull_request", "main", &moved),
            Some(true),
            "a file moved out of gateware/"
        );
        assert_eq!(
            repo.runs_cocotb("pull_request", "main", &[("gateware/sim.py", None)]),
            Some(true),
            "a file removed from gateware/"
        );
        for event in ["push", "workflow_dispatch"] {
            assert_eq!(
                repo.runs_cocotb(event, "main", &[doc]),
                Some(true),
                "{event}"
            );
        }
        assert_eq!(
            repo.runs_cocotb("pull_request", "no-such-base", &[doc]),
            None,
            "a base it can't compare with"
        );
    }

    /// The Quality Gate's step "Which steps this run needs": on a pull request, project #7's QEMU
    /// tests run when it changes one of the paths the step lists, and only then: `riscv-computer/`,
    /// the pump guard's pump side, 9P's messages and the console, which partitions there run,
    /// the simulated well, which the build tool plays, the root `Cargo.toml`, which those
    /// crates' manifests take their edition from, the workflows, a .cargo folder at the root, which
    /// Cargo reads from every folder below it, or `.gitattributes`, which changes the bytes git
    /// checks out; on a push to main or a run started by hand, always. That the step lists each
    /// crate project #7's manifests name outside `riscv-computer/` is
    /// [`every_rust_file_of_project_7_is_in_the_trusted_base`]'s; that the tests read nothing else
    /// in the repo is not tested.
    #[test]
    fn the_gate_runs_project_7_s_qemu_tests_on_a_pull_request_only_when_it_changes_a_path_it_lists()
    {
        let repo = Scratch::new("plan-qemu", "Which steps this run needs");
        repo.write("riscv-computer/README.md", "r\n");
        repo.write("docs/a.md", "a\n");
        repo.commit("main with project #7 and a doc");
        let doc = ("docs/a.md", Some("b\n"));
        for (why, edits) in [
            ("a doc", vec![doc]),
            ("the spec", vec![("docs/riscv-computer.md", Some("x\n"))]),
            ("the gateware", vec![("gateware/sim.py", Some("x\n"))]),
            (
                "the root workspace's lock",
                vec![("Cargo.lock", Some("x\n"))],
            ),
            ("the trusted base", vec![("trusted-base.toml", Some("x\n"))]),
            (
                "other firmware",
                vec![("firmware/enforcer/src/lib.rs", Some("x\n"))],
            ),
            (
                "a crate's own manifest",
                vec![("crates/repo/Cargo.toml", Some("x\n"))],
            ),
            ("nothing", vec![]),
        ] {
            assert_eq!(
                repo.runs_qemu("pull_request", "main", &edits),
                Some(false),
                "{why}"
            );
        }
        for path in [
            "riscv-computer/README.md",
            "riscv-computer/xtask/src/lib.rs",
            "riscv-computer/initializer/tentzhen.rs",
            "riscv-computer/loader/tentzhen.rs",
            "firmware/pump-guard/src/lib.rs",
            "firmware/pump-guard/Cargo.toml",
            "firmware/ninep/src/serve.rs",
            "firmware/ninep/Cargo.toml",
            "firmware/ninep/plan9/driver.c",
            "firmware/console/src/lib.rs",
            "firmware/console/Cargo.toml",
            "crates/well/src/modbus.rs",
            "crates/well/Cargo.toml",
            "Cargo.toml",
            ".github/workflows/quality-gate.yml",
            ".cargo/config.toml",
            ".gitattributes",
            "riscv-computer/é b.rs",
        ] {
            assert_eq!(
                repo.runs_qemu("pull_request", "main", &[doc, (path, Some("x\n"))]),
                Some(true),
                "{path}"
            );
        }
        let moved = [
            ("riscv-computer/README.md", None),
            ("docs/README.md", Some("r\n")),
        ];
        assert_eq!(
            repo.runs_qemu("pull_request", "main", &moved),
            Some(true),
            "a file moved out of riscv-computer/"
        );
        for event in ["push", "workflow_dispatch"] {
            assert_eq!(repo.runs_qemu(event, "main", &[doc]), Some(true), "{event}");
        }
    }

    /// The cocotb tests, and the step that restores OSS CAD Suite's archive for them, follow the
    /// step "Which steps this run needs", whose job theirs needs, and so do project #7's QEMU
    /// tests and the two steps that give them their tools; each one's `if:` is exactly its part
    /// of the plan (the tools are built only when the cache has none), and no other step reads
    /// the plan but the last job's, so it skips nothing else.
    #[test]
    fn only_the_cocotb_and_qemu_steps_follow_the_plan() {
        let (_, gate) = workflows()
            .into_iter()
            .find(|(f, _)| f == "quality-gate.yml")
            .unwrap();
        let steps: Vec<&str> = gate.split("\n      - ").skip(1).collect();
        let named = |prefix: &str| -> usize {
            let found: Vec<usize> = (0..steps.len())
                .filter(|&i| steps[i].starts_with(&format!("name: {prefix}")))
                .collect();
            assert_eq!(found.len(), 1, "one step named {prefix:?}");
            found[0]
        };
        let plan = named("Which steps this run needs\n");
        for needed in [
            "\n        id: plan\n",
            "\n          EVENT: ${{ github.event_name }}\n",
            "\n          BASE: origin/main\n",
        ] {
            assert!(steps[plan].contains(needed), "the plan lacks {needed:?}");
        }
        let jobs = jobs(&gate);
        let job = |name: &str| -> &str {
            let found = jobs.iter().find(|(n, _)| n == name);
            &found.unwrap_or_else(|| panic!("no job {name}")).1
        };
        assert!(job("plan").contains(
            "    outputs:
      cocotb: ${{ steps.plan.outputs.cocotb }}
      qemu: ${{ steps.plan.outputs.qemu }}
"
        ));
        assert!(job("plan").contains("      - name: Which steps this run needs\n"));
        for (name, step) in [
            ("cocotb", "      - name: The gateware's cocotb tests"),
            ("riscv-computer", "      - name: \"Project #7's QEMU tests"),
        ] {
            assert!(job(name).contains("\n    needs: plan\n"), "{name}");
            assert!(job(name).contains(step), "{name}");
        }
        let cocotb = "        if: needs.plan.outputs.cocotb == 'true'";
        let qemu = "        if: needs.plan.outputs.qemu == 'true'";
        let expected = [
            (named("OSS CAD Suite's archive, from the cache\n"), cocotb),
            (named("The gateware's cocotb tests"), cocotb),
            (named("\"Project #7's tools, from the cache\"\n"), qemu),
            (
                named("\"Project #7's tools, built from their sources\"\n"),
                "        if: needs.plan.outputs.qemu == 'true' && steps.riscv-tools.outputs.cache-hit != 'true'",
            ),
            (named("\"Project #7's QEMU tests"), qemu),
        ];
        let following: Vec<usize> = (0..steps.len())
            .filter(|&i| steps[i].contains("        if: needs.plan"))
            .collect();
        assert_eq!(
            following,
            expected.iter().map(|(i, _)| *i).collect::<Vec<_>>(),
            "only the cocotb and QEMU steps read the plan"
        );
        for (i, if_) in expected {
            let ifs: Vec<&str> = steps[i]
                .lines()
                .filter(|l| l.trim_start().starts_with("if:"))
                .collect();
            assert_eq!(ifs, [if_]);
        }
        assert!(
            steps[expected[2].0].contains("\n        id: riscv-tools\n"),
            "the cache step is the one the build's `if:` reads"
        );
    }

    /// The job main's ruleset requires, `Quality Gate`, needs every other job of its workflow,
    /// always runs, since GitHub counts a skipped job as one that passed (the comment beside it),
    /// and passes only when each of them succeeded and the plan said true or false of each thing
    /// it plans. No other job has an `if:`, so none is left out, and no other has its name. Only
    /// main's runs save what cargo built. Text, and the step's script run here: that GitHub gives
    /// the script each job's result is seen on a pull request.
    #[test]
    fn the_quality_gate_passes_only_when_every_other_job_did() {
        let (_, gate) = workflows()
            .into_iter()
            .find(|(f, _)| f == "quality-gate.yml")
            .unwrap();
        let jobs = jobs(&gate);
        let named = |text: &str| text.lines().any(|l| l == "    name: Quality Gate");
        let ((last, required), others) = jobs.split_last().unwrap();
        assert!(named(required), "{last} is the job the ruleset requires");
        assert!(others.len() >= 8);
        for (name, text) in others {
            assert!(!named(text), "{name} has the required job's name");
            assert!(
                !text.lines().any(|l| l.starts_with("    if:")),
                "{name} could be skipped"
            );
        }
        let names: Vec<&str> = others.iter().map(|(n, _)| n.as_str()).collect();
        let needs = format!("    needs: [{}]\n", names.join(", "));
        assert!(required.contains(&needs), "{last} lacks {needs:?}");
        assert!(required.contains("\n    if: always()\n"));
        for given in [
            "          RESULTS: ${{ join(needs.*.result, ' ') }}\n",
            "          COCOTB: ${{ needs.plan.outputs.cocotb }}\n",
            "          QEMU: ${{ needs.plan.outputs.qemu }}\n",
        ] {
            assert!(required.contains(given), "{last} lacks {given:?}");
        }
        let script = gate_step("Every job passed");
        let passes = |results: &str, cocotb: &str, qemu: &str| {
            let out = Command::new("bash")
                .args(["-e", "-c", &script])
                .env("RESULTS", results)
                .env("COCOTB", cocotb)
                .env("QEMU", qemu)
                .output()
                .unwrap();
            out.status.success()
        };
        let all = vec!["success"; others.len()];
        for (cocotb, qemu) in [("true", "true"), ("false", "true"), ("true", "false")] {
            assert!(passes(&all.join(" "), cocotb, qemu));
        }
        for at in 0..all.len() {
            for other in ["failure", "cancelled", "skipped"] {
                let mut results = all.clone();
                results[at] = other;
                assert!(!passes(&results.join(" "), "true", "true"), "{results:?}");
            }
        }
        for (results, cocotb, qemu) in [
            ("", "true", "true"),
            (all.join(" ").as_str(), "", "true"),
            (all.join(" ").as_str(), "true", ""),
        ] {
            assert!(
                !passes(results, cocotb, qemu),
                "{results:?} {cocotb} {qemu}"
            );
        }
        let saves: Vec<&str> = gate
            .split("\n      - ")
            .filter(|step| step.contains("uses: actions/cache/save@"))
            .collect();
        assert_eq!(saves.len(), 2);
        for step in saves {
            let only =
                "if: github.event_name == 'push' && steps.built.outputs.cache-hit != 'true'\n";
            assert!(step.starts_with(only), "{step}");
        }
    }

    /// The gate's two parts of the gateware's tests are one test and every test but that one, so
    /// that together they are all of them.
    #[test]
    fn the_gate_s_two_parts_of_the_gateware_s_tests_are_all_of_them() {
        let (_, gate) = workflows()
            .into_iter()
            .find(|(f, _)| f == "quality-gate.yml")
            .unwrap();
        let jobs = jobs(&gate);
        let (_, cocotb) = jobs.iter().find(|(n, _)| n == "cocotb").unwrap();
        let parts: Vec<&str> = cocotb
            .lines()
            .filter_map(|l| l.strip_prefix("            tests: "))
            .collect();
        let [one, rest] = parts[..] else {
            panic!("two parts: {parts:?}")
        };
        assert_eq!(rest, format!("gateware --deselect {one}"));
        let (file, test) = one.split_once("::").unwrap();
        let source = fs::read_to_string(root().join(file)).unwrap();
        let name = test.split('[').next().unwrap();
        assert!(source.contains(&format!("\ndef {name}(")), "{one}");
        assert!(cocotb.contains("\n          TESTS: ${{ matrix.tests }}\n"));
        assert!(cocotb.contains("\n          python3 -m pytest -q -rA $TESTS\n"));
    }

    /// Whether a dependency names exactly one version: `=x.y.z`, or for one from git, a whole
    /// commit id as its `rev`. None when its version is kept elsewhere: a path in this workspace,
    /// or [workspace.dependencies], which is checked in its own right.
    fn pinned(spec: &Value) -> Option<bool> {
        let exact = |v: Option<&str>| v.is_some_and(|v| v.starts_with('='));
        let commit = |v: Option<&str>| {
            v.is_some_and(|v| v.len() == 40 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        };
        match spec {
            Value::String(v) => Some(exact(Some(v))),
            Value::Table(t) if t.contains_key("path") || t.contains_key("workspace") => None,
            Value::Table(t) if t.contains_key("git") => {
                Some(commit(t.get("rev").and_then(Value::as_str)))
            }
            Value::Table(t) => Some(exact(t.get("version").and_then(Value::as_str))),
            _ => Some(false),
        }
    }

    #[test]
    fn what_counts_as_pinned() {
        let spec = |s: &str| -> Value { s.parse::<Table>().unwrap().remove("d").unwrap() };
        assert_eq!(pinned(&spec("d = \"=1.2.3\"")), Some(true));
        assert_eq!(pinned(&spec("d = { version = \"=1.2.3\" }")), Some(true));
        assert_eq!(pinned(&spec("d = \"1.2.3\"")), Some(false));
        assert_eq!(pinned(&spec("d = { version = \"^1\" }")), Some(false));
        assert_eq!(pinned(&spec("d = { git = \"https://x\" }")), Some(false));
        let rev = "f631577eb7def6fe6fb57fcaf7b8fd61bf144fcc";
        assert_eq!(
            pinned(&spec(&format!(
                "d = {{ git = \"https://x\", rev = \"{rev}\" }}"
            ))),
            Some(true)
        );
        assert_eq!(
            pinned(&spec("d = { git = \"https://x\", rev = \"f631577e\" }")),
            Some(false)
        );
        assert_eq!(
            pinned(&spec("d = { git = \"https://x\", branch = \"main\" }")),
            Some(false)
        );
        assert_eq!(
            pinned(&spec("d = { git = \"https://x\", tag = \"v1.0.0\" }")),
            Some(false)
        );
        let not_hex = "g631577eb7def6fe6fb57fcaf7b8fd61bf144fcc";
        assert_eq!(
            pinned(&spec(&format!(
                "d = {{ git = \"https://x\", rev = \"{not_hex}\" }}"
            ))),
            Some(false)
        );
        assert_eq!(pinned(&spec("d = { path = \"../d\" }")), None);
        assert_eq!(pinned(&spec("d = { workspace = true }")), None);
    }

    /// CLAUDE.md: "Pin every dependency version".
    #[test]
    fn every_dependency_is_pinned() {
        let found = manifests();
        assert!(
            found.len() > 3
                && [
                    "firmware/enforcer/Cargo.toml",
                    "riscv-computer/Cargo.toml",
                    "riscv-computer/step0/Cargo.toml",
                    "pico/line-adapter/Cargo.toml",
                    "pico/controller/Cargo.toml",
                    "pico/controller-trial/Cargo.toml"
                ]
                .iter()
                .all(|want| found.iter().any(|(at, _)| at == want)),
            "found {:?}",
            found.iter().map(|(at, _)| at).collect::<Vec<_>>()
        );
        for (at, m) in found {
            for (name, spec) in dependencies(&m) {
                assert!(
                    pinned(&spec) != Some(false),
                    "{at}: {name} is not pinned to one version: {spec}"
                );
            }
        }
    }

    /// docs/riscv-computer.md names the QEMU CPU for steps 0 and 1, and riscv-computer's xtask is
    /// what builds the kernel for it and boots it: the two say the same line.
    #[test]
    fn the_riscv_computer_spec_names_the_cpu_its_qemu_test_runs() {
        let doc = fs::read_to_string(root().join("docs/riscv-computer.md")).unwrap();
        let (_, after) = doc
            .split_once("The QEMU CPU for steps 0 and 1 is")
            .expect("the spec names the QEMU CPU");
        let block = after.split("```").nth(1).expect("a code block after it");
        let line = block.trim().replace("\\\n", "");
        let in_doc = line
            .strip_prefix("-cpu ")
            .expect("the block is a -cpu option");
        let code = fs::read_to_string(root().join("riscv-computer/xtask/src/lib.rs")).unwrap();
        let (_, rest) = code
            .split_once("pub const QEMU_CPU: &str = \"")
            .expect("xtask has QEMU_CPU");
        let in_code = &rest[..rest.find('"').unwrap()];
        assert_eq!(in_doc, in_code);
    }

    /// The Quality Gate builds project #7's tools at the versions riscv-computer/README.md's table
    /// gives: each URL in the step is one of the tools' archives at that version, fetched by its
    /// one curl, and each is checked against a sha256 the step holds; the cache it keeps them in
    /// has a key naming each version, so a version changed is a cache missed; and its QEMU step
    /// runs every ignored test of the build tool, which are all of project #7's, with those tools
    /// first on the PATH, then fails unless each tool's version the tests recorded is the table's,
    /// git's alone excepted, and then removes the kernels' builds. No step of the gate continues
    /// on an error, and neither of these two steps' scripts lets a command fail. The claims in
    /// steps.toml and trusted-base.toml name the same QEMU. Not seen: a URL put together by the
    /// shell, a fetch by another program than curl, an attribute split over lines.
    #[test]
    fn the_gate_builds_project_7_s_tools_at_the_versions_its_readme_names() {
        let readme = fs::read_to_string(root().join("riscv-computer/README.md")).unwrap();
        let (_, table) = readme
            .split_once("| tool | version |\n|---|---|\n")
            .expect("the README has its table of tools");
        let rows: Vec<(&str, &str)> = table
            .lines()
            .take_while(|l| l.starts_with('|'))
            .map(|l| {
                let cells: Vec<&str> = l.split('|').map(str::trim).collect();
                (cells[1], cells[2].split_whitespace().next().unwrap())
            })
            .collect();
        let versions: BTreeMap<&str, &str> = rows.iter().copied().collect();
        let v = |tool: &str| {
            *versions
                .get(tool)
                .unwrap_or_else(|| panic!("the README's table has no {tool}"))
        };
        let (binutils, gcc, dtc, qemu) = (
            v("riscv64-elf-ld"),
            v("riscv64-elf-gcc"),
            v("dtc"),
            v("qemu-system-riscv64"),
        );
        let (cmake, ninja, uv) = (v("cmake"), v("ninja"), v("uv"));
        let fetched = [
            format!("https://ftp.gnu.org/gnu/binutils/binutils-{binutils}.tar.xz"),
            format!("https://ftp.gnu.org/gnu/gcc/gcc-{gcc}/gcc-{gcc}.tar.xz"),
            format!("https://mirrors.edge.kernel.org/pub/software/utils/dtc/dtc-{dtc}.tar.xz"),
            format!("https://download.qemu.org/qemu-{qemu}.tar.xz"),
            format!(
                "https://github.com/Kitware/CMake/releases/download/v{cmake}/cmake-{cmake}-linux-x86_64.tar.gz"
            ),
            format!(
                "https://github.com/ninja-build/ninja/releases/download/v{ninja}/ninja-linux.zip"
            ),
            format!(
                "https://github.com/astral-sh/uv/releases/download/{uv}/uv-x86_64-unknown-linux-gnu.tar.gz"
            ),
        ];
        let build = gate_step("\"Project #7's tools, built from their sources\"");
        let urls: Vec<&str> = build
            .split_whitespace()
            .filter(|w| w.contains("://"))
            .collect();
        assert_eq!(urls, fetched, "the archives the step fetches");
        assert_eq!(
            build.matches("curl").count(),
            1,
            "the step fetches with one curl"
        );
        let (_, sums) = build
            .split_once("sha256sum -c - <<'EOF'\n")
            .expect("the step checks the archives' sha256");
        let sums: Vec<(&str, &str)> = sums
            .lines()
            .take_while(|l| *l != "EOF")
            .map(|l| l.split_once("  ").expect("`<sha256>  <file>`"))
            .collect();
        let files: Vec<&str> = fetched
            .iter()
            .map(|u| u.rsplit('/').next().unwrap())
            .collect();
        assert_eq!(
            sums.iter().map(|(_, f)| *f).collect::<Vec<_>>(),
            files,
            "each archive fetched is checked, and nothing else"
        );
        for (sum, file) in sums {
            assert!(
                sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()),
                "{file}: {sum:?} is no sha256"
            );
        }
        let workflow =
            fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        let (_, cache) = workflow
            .split_once("- name: \"Project #7's tools, from the cache\"\n")
            .expect("the gate caches project #7's tools");
        let cache = &cache[..cache.find("\n      - ").unwrap()];
        assert!(cache.contains("\n          path: ~/riscv-computer-tools\n"));
        let key = cache
            .lines()
            .find_map(|l| l.trim().strip_prefix("key: "))
            .expect("the cache has a key");
        for (name, version) in [
            ("binutils", binutils),
            ("gcc", gcc),
            ("dtc", dtc),
            ("qemu", qemu),
            ("cmake", cmake),
            ("ninja", ninja),
            ("uv", uv),
        ] {
            assert!(
                key.contains(&format!("-{name}-{version}-")),
                "the cache's key {key:?} doesn't name {name} {version}"
            );
        }
        assert!(build.contains("\ntools=\"$HOME/riscv-computer-tools\"\n"));
        let tests = gate_step(
            "\"Project #7's QEMU tests: its system built from source and booted on QEMU\"",
        );
        let lines: Vec<&str> = tests.lines().collect();
        let path = lines
            .iter()
            .position(|l| *l == "export PATH=\"$HOME/riscv-computer-tools/bin:$PATH\"")
            .expect("the tools go first on the PATH");
        let run = lines
            .iter()
            .position(|l| *l == "cargo test --locked -p xtask -- --ignored")
            .expect("every ignored test of the build tool runs");
        assert!(path < run);
        let check = lines
            .iter()
            .position(|l| *l == "while read -r tool version; do")
            .expect("the step checks the versions the tests ran with");
        assert_eq!(
            lines[check + 1..check + 4],
            [
                r#"  grep -qE "^$tool: (.*[^0-9.])?${version//./\\.}([^0-9]|\$)" target/xtask/verified/versions.txt ||"#,
                r#"    { echo "$tool is not at $version"; exit 1; }"#,
                "done <<'EOF'",
            ],
            "the check fails on a tool not at its version"
        );
        let checked: Vec<(&str, &str)> = lines[check + 4..]
            .iter()
            .take_while(|l| **l != "EOF")
            .map(|l| l.split_once(' ').expect("`<tool> <version>`"))
            .collect();
        let expected: Vec<(&str, &str)> =
            rows.iter().copied().filter(|(t, _)| *t != "git").collect();
        assert_eq!(
            checked, expected,
            "the versions checked are the README's, but git's"
        );
        let rm = lines
            .iter()
            .position(|l| *l == "rm -rf target/xtask")
            .expect("the step removes the kernels' builds");
        assert!(run < check && check < rm);
        assert!(
            !workflow.contains("continue-on-error"),
            "a step of the gate continues on an error"
        );
        for script in [&build, &tests] {
            assert!(script.starts_with("set -euo pipefail\n"), "{script}");
            for weak in ["set +", "|| true", "|| :"] {
                assert!(!script.contains(weak), "{weak:?} lets a command fail");
            }
        }
        // That runs every QEMU test only while each ignored test is the build tool's.
        fn ignored_outside(dir: &Path, xtask: &Path, target: &Path, out: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if path != xtask && path != target {
                        ignored_outside(&path, xtask, target, out);
                    }
                } else if path.extension().is_some_and(|e| e == "rs")
                    && fs::read_to_string(&path).unwrap().lines().any(|l| {
                        let l = l.trim();
                        l.starts_with("#[") && l.contains("ignore")
                    })
                {
                    out.push(path);
                }
            }
        }
        let project = root().join("riscv-computer");
        let mut outside = Vec::new();
        ignored_outside(
            &project,
            &project.join("xtask"),
            &project.join("target"),
            &mut outside,
        );
        assert_eq!(
            outside,
            Vec::<PathBuf>::new(),
            "ignored tests the gate doesn't run"
        );
        let steps = fs::read_to_string(root().join("riscv-computer/steps.toml")).unwrap();
        let (_, claim) = steps
            .split_once("id = \"qemu-in-ci\"\n")
            .expect("steps.toml has qemu-in-ci");
        let says = claim.lines().next().unwrap();
        assert!(
            says.contains(&format!("QEMU {qemu}")),
            "qemu-in-ci says {says:?}"
        );
        let base = fs::read_to_string(root().join("trusted-base.toml")).unwrap();
        for (file, text) in [("steps.toml", &steps), ("trusted-base.toml", &base)] {
            for (i, _) in text.match_indices("QEMU ") {
                let named: String = text[i + 5..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect();
                let named = named.trim_end_matches('.');
                assert!(
                    named.is_empty() || named == qemu,
                    "{file} names QEMU {named}"
                );
            }
        }
    }

    /// docs/riscv-computer.md cites seL4 and rust-sel4 at the commits it read them at, and says
    /// step 0 builds them "at the commits read here"; riscv-computer's README names them too, and
    /// so do their entries in trusted-base.toml. The build tool fetches those commits: each commit
    /// cited right after a repo's name is a prefix of the one it fetches. A commit cited bare ("at
    /// 3338f802") is not seen.
    #[test]
    fn the_riscv_computer_spec_reads_the_commits_its_build_fetches() {
        let doc = fs::read_to_string(root().join("docs/riscv-computer.md")).unwrap();
        let readme = fs::read_to_string(root().join("riscv-computer/README.md")).unwrap();
        let base = fs::read_to_string(root().join("trusted-base.toml")).unwrap();
        let code = fs::read_to_string(root().join("riscv-computer/xtask/src/lib.rs")).unwrap();
        let constant = |name: &str| {
            let (_, rest) = code
                .split_once(&format!("pub const {name}: &str = \""))
                .unwrap_or_else(|| panic!("xtask has {name}"));
            rest[..40].to_string()
        };
        // The hex after each "<repo>", "<repo> at" or "<repo> (", seven digits or more.
        let cited = |text: &str, repo: &str| -> Vec<String> {
            text.match_indices(repo)
                .filter_map(|(i, _)| {
                    let rest = &text[i + repo.len()..];
                    let rest = rest.strip_prefix(" at").unwrap_or(rest);
                    let rest = rest.trim_start_matches([' ', '(']);
                    let hex: String = rest.chars().take_while(char::is_ascii_hexdigit).collect();
                    (hex.len() >= 7).then_some(hex)
                })
                .collect()
        };
        for (name, in_doc, in_readme) in [
            ("SEL4_COMMIT", "seL4/seL4", "fetches seL4"),
            ("RUST_SEL4_COMMIT", "seL4/rust-sel4", "and rust-sel4"),
        ] {
            let commit = constant(name);
            for (file, text, repo) in [
                ("docs/riscv-computer.md", &doc, in_doc),
                ("riscv-computer/README.md", &readme, in_readme),
                ("trusted-base.toml", &base, in_doc),
            ] {
                let found = cited(text, repo);
                assert!(!found.is_empty(), "{file} cites no commit after {repo:?}");
                for c in found {
                    assert!(
                        commit.starts_with(&c),
                        "{file}: {repo} at {c}, not {commit}"
                    );
                }
            }
        }
    }

    /// Whether a `tests.rs` holds only tests, from whether it is in a `bin/` folder, whose files
    /// Cargo builds as programs, and from the module files beside it (`lib.rs`, `main.rs`,
    /// `mod.rs`): they name `mod tests` once, as `#[cfg(test)] mod tests;` on lines of their own.
    fn only_tests(in_bin: bool, beside: &[String]) -> bool {
        !in_bin
            && beside
                .iter()
                .map(|text| text.matches("mod tests").count())
                .sum::<usize>()
                == 1
            && beside
                .iter()
                .any(|text| text.contains("\n#[cfg(test)]\nmod tests;\n"))
    }

    /// What in a Rust file of project #7 would build code the walk doesn't find by its name, or
    /// keep rustfmt's layout, which the line count reads, off a part of it.
    fn escapes_the_count(text: &str) -> Option<&'static str> {
        if let Some(word) = ["#[path", "include!", "rustfmt::skip"]
            .into_iter()
            .find(|p| text.contains(p))
        {
            return Some(word);
        }
        // A `path` given inside another attribute, as `#[cfg_attr(all(), path = "a.rs")]`: the
        // word `path`, and then `=`, between the `#[` or `#![` that begins a line, as rustfmt
        // lays an item's attribute out, and the `]` that closes it.
        let mut at = 0;
        for line in text.split_inclusive('\n') {
            let from = at + (line.len() - line.trim_start().len());
            at += line.len();
            let Some(rest) = text[from..]
                .strip_prefix("#[")
                .or_else(|| text[from..].strip_prefix("#!["))
            else {
                continue;
            };
            let mut depth = 1;
            let end = rest.find(|ch| {
                depth += i32::from(ch == '[') - i32::from(ch == ']');
                depth == 0
            });
            let attribute = &rest[..end.unwrap_or(rest.len())];
            let named = attribute.match_indices("path").any(|(at, word)| {
                let word_before = attribute[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|ch| ch.is_alphanumeric() || ch == '_');
                !word_before && attribute[at + word.len()..].trim_start().starts_with('=')
            });
            if named {
                return Some("path =");
            }
        }
        None
    }

    /// The files and folders a Cargo manifest names: every `path` and `build` string, at any depth,
    /// and its workspace's `members`.
    fn manifest_paths(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Table(table) => {
                for (key, value) in table {
                    match (key.as_str(), value) {
                        ("path" | "build", Value::String(s)) => out.push(s.clone()),
                        ("members", Value::Array(members)) => out.extend(
                            members
                                .iter()
                                .map(|m| m.as_str().expect("a member is a string").to_string()),
                        ),
                        _ => manifest_paths(value, out),
                    }
                }
            }
            Value::Array(values) => values.iter().for_each(|v| manifest_paths(v, out)),
            _ => {}
        }
    }

    #[test]
    fn what_could_escape_project_7_s_count_is_seen() {
        let declared = "fn a() {}\n\n#[cfg(test)]\nmod tests;\n".to_string();
        assert!(only_tests(false, std::slice::from_ref(&declared)));
        for (in_bin, beside, why) in [
            (true, vec![declared.clone()], "in a bin/ folder"),
            (false, vec![], "declared by nothing beside it"),
            (
                false,
                vec![declared.clone(), "mod tests; // also\n".to_string()],
                "declared twice",
            ),
            (
                false,
                vec!["fn a() {}\nmod tests;\n".to_string()],
                "declared outside #[cfg(test)]",
            ),
        ] {
            assert!(!only_tests(in_bin, &beside), "{why}");
        }

        assert_eq!(
            escapes_the_count(
                "const A: &str = include_str!(\"a\");\nconst B: &[u8] = include_bytes!(\"b\");\n"
            ),
            None
        );
        for (text, what) in [
            ("#[path = \"tests.rs\"]\nmod helpers;\n", "#[path"),
            ("include!(\"code.in\");\n", "include!"),
            ("#[rustfmt::skip]\nfn a() {}\n", "rustfmt::skip"),
            ("#[cfg_attr(all(), path = \"../a.rs\")]\nmod a;\n", "path ="),
            (
                "#[cfg_attr(\n    all(),\n    path=\"a.rs\"\n)]\nmod a;\n",
                "path =",
            ),
            (
                "#![cfg_attr(feature = \"a\", allow(b), path = \"a.rs\")]\n",
                "path =",
            ),
            (
                "#[cfg_attr(a, derive(B), cfg_attr(c, d([e]), path = \"a.rs\"))]\nmod a;\n",
                "path =",
            ),
            (
                "mod b {\n    #[cfg_attr(all(), path = \"a.rs\")]\n    mod a;\n}\n",
                "path =",
            ),
        ] {
            assert_eq!(escapes_the_count(text), Some(what), "{text}");
        }
        for text in [
            "#[derive(Debug)]\nstruct A;\nfn a() {\n    let path = \"a.rs\";\n}\n",
            "#[arg(value_name = \"path\")]\nfile: String,\n",
            "#[serde(rename = \"a\")]\nlet xpath = [0];\nlet path = xpath[0];\n",
            "#[cfg_attr(test, allow(unused))]\nconst DEPATH: &str = \"path = 1\";\n",
            "let a = line.starts_with(\"#[\");\nlet path = 1;\nlet b = c[0];\n",
            "#[cfg_attr(a, b(xpath = \"c\", my_path = \"d\"))]\nmod a;\n",
        ] {
            assert_eq!(escapes_the_count(text), None, "{text}");
        }

        let manifest: Value = toml::from_str(
            r#"
            [package]
            name = "a"
            version = "0.0.0"
            build = "build.rs"
            [lib]
            path = "src/lib.rs"
            [[bin]]
            name = "b"
            path = "src/b.rs"
            [dependencies]
            c = { path = "../c" }
            d = "1"
            [workspace]
            members = ["e"]
            [patch.crates-io]
            f = { path = "../f" }
            "#,
        )
        .unwrap();
        let mut paths = Vec::new();
        manifest_paths(&manifest, &mut paths);
        paths.sort();
        assert_eq!(
            paths,
            ["../c", "../f", "build.rs", "e", "src/b.rs", "src/lib.rs"]
        );
    }

    /// Project #7's code is ours, and nothing proves it but for the reader of a 9P frame. So each
    /// of its Rust files is in an entry of trusted-base.toml, which gives its lines, or is listed
    /// there as code that nothing rests on (`[[untrusted]]`), or as proved code or its proof, which
    /// are counted beside the entries (docs/riscv-computer.md, "The proof bar";
    /// [`a_proved_file_has_no_function_without_a_contract`] for what a proved file is held to). A
    /// `tests.rs` holds tests, not code that runs or builds the system, and is left out when
    /// [`only_tests`] says so, and with it the files of a `tests/` folder beside it, which are its
    /// modules. So that the files Cargo builds are the ones found here by name, and laid out as
    /// rustfmt lays them out, no file uses what [`escapes_the_count`] lists, and what each manifest
    /// names ([`manifest_paths`]) is in the repo and is no `tests.rs`. A manifest may name a
    /// crate's folder outside `riscv-computer/`, as the pump guard's partition names its pump side,
    /// step 4's partitions 9P's messages and the console, and the build tool the simulated well:
    /// that crate is then project #7's code too, so its files are held to all of the above, and
    /// since the QEMU tests then build it, the Quality Gate's step "Which steps this run needs" is
    /// to list its folder, and the root `Cargo.toml` if its manifest takes anything from the
    /// workspace's. The workspace's `target/`, which its builds write, is not walked.
    #[test]
    fn every_rust_file_of_project_7_is_in_the_trusted_base() {
        fn walk(dir: &Path, skip: &Path, out: &mut Vec<PathBuf>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    if path != skip {
                        walk(&path, skip, out);
                    }
                } else if path.extension().is_some_and(|e| e == "rs")
                    || path.file_name().is_some_and(|n| n == "Cargo.toml")
                {
                    out.push(path);
                }
            }
        }
        let base = manifest(&root().join("trusted-base.toml"));
        let listed: BTreeSet<&str> = base["entry"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e.get("code"))
            .chain(
                base["proved"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .flat_map(|p| [p.get("code"), p.get("proof")])
                    .flatten(),
            )
            .chain(
                base["untrusted"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter_map(|u| u.get("code")),
            )
            .flat_map(|files| files.as_array().unwrap())
            .map(|file| file.as_str().unwrap())
            .collect();
        let repo = root().canonicalize().unwrap();
        let inside = repo.join("riscv-computer");
        let in_repo = |path: &Path| {
            let rel = path.strip_prefix(&repo).unwrap().to_string_lossy();
            rel.replace('\\', "/")
        };
        let gate = fs::read_to_string(repo.join(".github/workflows/quality-gate.yml")).unwrap();
        let (_, listed_paths) = gate
            .split_once("              case \"$f\" in\n                riscv-computer/* | ")
            .unwrap();
        let (listed_paths, _) = listed_paths.split_once(") qemu=true ;;").unwrap();
        let runs_qemu: BTreeSet<&str> = listed_paths
            .split(['|', '\\', '\n'])
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        // Project #7's folder, and then each crate's folder a manifest names outside it.
        let mut folders = vec![inside.clone()];
        let mut walked = BTreeSet::new();
        let mut files = Vec::new();
        while let Some(folder) = folders.pop() {
            if !walked.insert(folder.clone()) {
                continue;
            }
            let from = files.len();
            walk(&folder, &inside.join("target"), &mut files);
            for file in &files[from..] {
                if !file.ends_with("Cargo.toml") {
                    continue;
                }
                let rel = in_repo(file);
                let mut paths = Vec::new();
                manifest_paths(&Value::Table(manifest(file)), &mut paths);
                for named in paths {
                    let at = file.parent().unwrap().join(&named).canonicalize();
                    let at = at.unwrap_or_else(|e| panic!("{rel} names {named}: {e}"));
                    assert!(
                        at.starts_with(&repo)
                            && !at.starts_with(inside.join("target"))
                            && !at.ends_with("tests.rs"),
                        "{rel} names {named}, which is outside the repo, in target/ or a tests.rs"
                    );
                    if at.starts_with(&inside) {
                        continue;
                    }
                    assert!(
                        at.join("Cargo.toml").is_file(),
                        "{rel} names {named}, outside riscv-computer/, which is no crate's folder"
                    );
                    let listed = format!("{}/*", in_repo(&at));
                    assert!(
                        runs_qemu.contains(listed.as_str()),
                        "{rel} names {named}, and the Quality Gate's step \"Which steps this run \
                         needs\" doesn't run project #7's QEMU tests for {listed}"
                    );
                    let its_manifest = fs::read_to_string(at.join("Cargo.toml")).unwrap();
                    assert!(
                        !its_manifest.contains("workspace = true")
                            || runs_qemu.contains("Cargo.toml"),
                        "{named} takes from the root Cargo.toml, which the Quality Gate's step \
                         \"Which steps this run needs\" doesn't run project #7's QEMU tests for"
                    );
                    folders.push(at);
                }
            }
        }
        for outside in [
            "firmware/pump-guard",
            "firmware/ninep",
            "firmware/console",
            "crates/well",
            "firmware/menu",
            "firmware/masseur",
            "firmware/line-adapter",
        ] {
            assert!(
                walked.contains(&repo.join(outside)),
                "{outside} is no longer walked: {walked:?}"
            );
        }
        let (mut rust, mut manifests) = (0, 0);
        for file in files {
            let rel = in_repo(&file);
            if file.ends_with("Cargo.toml") {
                manifests += 1;
                continue;
            }
            rust += 1;
            let text = fs::read_to_string(&file).unwrap();
            if let Some(what) = escapes_the_count(&text) {
                panic!("{rel} uses {what}, which can build code this check doesn't find");
            }
            // One of a `tests.rs`'s own modules, which nothing else can name: `escapes_the_count`
            // refuses the attribute that would, and that `tests.rs` is held to the rule below.
            let folder = file.parent().unwrap();
            if folder.ends_with("tests") && folder.with_extension("rs").is_file() {
                continue;
            }
            if file.ends_with("tests.rs") {
                let beside: Vec<String> = ["lib.rs", "main.rs", "mod.rs"]
                    .iter()
                    .filter_map(|name| fs::read_to_string(file.with_file_name(name)).ok())
                    .collect();
                let in_bin = file.parent().unwrap().ends_with("bin");
                assert!(
                    only_tests(in_bin, &beside),
                    "{rel} is left out of trusted-base.toml as tests only outside a bin/ folder, \
                     and if lib.rs, main.rs or mod.rs beside it names `mod tests` once, as \
                     `#[cfg(test)] mod tests;`"
                );
                continue;
            }
            assert!(
                listed.contains(rel.as_str()),
                "{rel} is in no entry of trusted-base.toml, and is not listed there as proved \
                 code, as proof or as code that nothing rests on"
            );
        }
        assert!(rust > 0 && manifests > 0);
    }

    /// The first function in a Rust source that carries no contract: a line that is no comment
    /// and has the word `fn`, and is not the line after the end of a `verus_spec` attribute,
    /// which is `))]` as a contract is written. It reads the source as rustfmt lays it out, and
    /// takes a contract's own line with that word in it for a function too.
    fn bare_function(source: &str) -> Option<&str> {
        let mut open = false;
        let mut contract = false;
        for line in source.lines().map(str::trim) {
            let function = !line.starts_with("//") && line.split_whitespace().any(|w| w == "fn");
            if function && !contract {
                return Some(line);
            }
            contract = open && line == "))]";
            open =
                (open && !contract) || line.starts_with("#[cfg_attr(verus_keep_ghost, verus_spec(");
        }
        None
    }

    /// The first line of a Rust source that a proved file may not have, as rustfmt lays the
    /// source out. At the file's left edge a line begins a `use`, an attribute for Verus, a
    /// `derive`, a function, a struct or an `impl`, or ends one of those; in an `impl`, one
    /// step in, it begins a `verus_spec` or a function, or ends one. A deeper line is a
    /// contract's, a signature's or a body's. So a constant, a static, a macro, a module, a
    /// trait or a type's alias is no part of a proved file. Comments and blank lines are left
    /// out.
    fn not_of_a_proved_file(source: &str) -> Option<&str> {
        const VERUS: [&str; 3] = [
            "#[cfg_attr(verus_keep_ghost, ",
            "))]",
            "#[cfg(verus_keep_ghost)]",
        ];
        const FUNCTION: [&str; 5] = ["fn ", "pub fn ", "pub(crate) fn ", "}", ") "];
        const ITEM: [&str; 7] = [
            "use ",
            "#[derive(",
            "struct ",
            "pub struct ",
            "pub(crate) struct ",
            "impl ",
            "impl<",
        ];
        let mut in_impl = false;
        for line in source.lines() {
            let text = line.trim_start();
            if text.is_empty() || text.starts_with("//") {
                continue;
            }
            let begins = |words: &[&str]| words.iter().any(|word| text.starts_with(word));
            let allowed = match line.len() - text.len() {
                0 => begins(&VERUS) || begins(&FUNCTION) || begins(&ITEM),
                4 if in_impl => begins(&VERUS[..2]) || begins(&FUNCTION),
                _ => true,
            };
            if !allowed {
                return Some(line);
            }
            if line.len() == text.len() {
                in_impl = text.starts_with("impl") && text.ends_with('{');
            }
        }
        None
    }

    /// Whether a Rust file is a module that only Verus is given: the `lib.rs` beside it names it
    /// once, as `mod <name>;` on the line after `#[cfg(verus_keep_ghost)]`. `None` when another
    /// attribute is on the line before, which this does not read.
    fn for_verus_alone(file: &str) -> Option<bool> {
        let path = root().join(file);
        let name = path.file_stem().unwrap().to_str().unwrap();
        let lib = fs::read_to_string(path.with_file_name("lib.rs"))
            .unwrap_or_else(|e| panic!("{file} has no lib.rs beside it: {e}"));
        let lines: Vec<&str> = lib.lines().collect();
        let named: Vec<usize> = (0..lines.len())
            .filter(|&i| {
                let line = lines[i].strip_prefix("pub ").unwrap_or(lines[i]);
                line.strip_prefix("mod ")
                    .and_then(|l| l.strip_suffix(';'))
                    .is_some_and(|l| l == name)
            })
            .collect();
        assert_eq!(named.len(), 1, "{file}: lib.rs beside it names it once");
        let before = if named[0] > 0 {
            lines[named[0] - 1].trim()
        } else {
            ""
        };
        match before {
            "#[cfg(verus_keep_ghost)]" => Some(true),
            _ if before.starts_with('#') => None,
            _ => Some(false),
        }
    }

    /// What the trusted base lists as proved is counted as proved code, and not as code that
    /// nothing proves. So a proved file holds functions, each under a contract, a struct and
    /// its `impl`, and nothing else ([`not_of_a_proved_file`], [`bare_function`]); its module
    /// is declared in the `lib.rs` beside it under no attribute, so to every compiler; and it
    /// is in the folder of one crate that the Quality Gate runs Verus over, as its proof's files
    /// are and the file its claim's `proof` names. The gate runs it over no crate that has no
    /// proved code here. Its proof's files are declared for Verus alone, so nothing in them is
    /// built. That a declaration means what it says rests on [`unproved`], which holds each of the
    /// two crates to name what Verus alone sets in two forms and no other. What a contract says is
    /// not held here: a contract of `true` would pass. For 9P's reader the contracts on `read` and
    /// `size` are held word for word by [`the_gate_runs_every_check_of_the_9p_messages`], and for
    /// the dock's the one on `read` by [`the_gate_runs_every_check_of_the_dock_s_words`].
    #[test]
    fn a_proved_file_has_no_function_without_a_contract() {
        let base = manifest(&root().join("trusted-base.toml"));
        let proved = base["proved"].as_array().unwrap();
        assert!(!proved.is_empty());
        // The crates the gate runs Verus over, by their folders.
        let gate = fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        let folders: Vec<PathBuf> = gate
            .split("/verus\" --crate-type=lib --edition=")
            .skip(1)
            .map(|run| {
                let crate_root = Path::new(run.split_whitespace().nth(1).unwrap());
                assert!(crate_root.ends_with("src/lib.rs") && root().join(crate_root).is_file());
                crate_root.parent().unwrap().to_path_buf()
            })
            .collect();
        let claims = claims();
        let mut with_proof = Vec::new();
        let files = |p: &Value, key: &str| -> Vec<String> {
            let list = p.get(key).and_then(Value::as_array);
            let list = list.map(|l| l.iter().map(|f| f.as_str().unwrap().to_string()));
            list.map(Iterator::collect).unwrap_or_default()
        };
        for p in proved {
            let id = p["id"].as_str().unwrap();
            let (_, claim) = claims
                .iter()
                .find(|(_, c)| c["id"].as_str() == p["claim"].as_str() && c.contains_key("proof"))
                .unwrap_or_else(|| panic!("{id}: no step and no stage has its claim"));
            let (theorem, _) = claim["proof"].as_str().unwrap().split_once(';').unwrap();
            let folder = Path::new(theorem).parent().unwrap();
            assert!(
                folders.iter().any(|f| f == folder),
                "{id}: its claim's proof is not in a crate the gate runs Verus over"
            );
            with_proof.push(folder.to_path_buf());
            for file in files(p, "code").iter().chain(&files(p, "proof")) {
                assert_eq!(
                    Path::new(file).parent(),
                    Some(folder),
                    "{id}: {file} is not in the crate its claim's proof is in"
                );
            }
            for file in &files(p, "code") {
                let text = fs::read_to_string(root().join(file)).unwrap();
                assert!(
                    text.contains("\nfn ") || text.contains(" fn "),
                    "{id}: {file}"
                );
                assert_eq!(bare_function(&text), None, "{id}: {file}");
                assert_eq!(not_of_a_proved_file(&text), None, "{id}: {file}");
                assert_eq!(
                    for_verus_alone(file),
                    Some(false),
                    "{id}: {file} is listed as code, and its module is declared under an attribute"
                );
            }
            for file in &files(p, "proof") {
                assert_eq!(
                    for_verus_alone(file),
                    Some(true),
                    "{id}: {file} is listed as proof, and is not declared for Verus alone"
                );
            }
        }
        with_proof.sort();
        let mut folders = folders;
        folders.sort();
        assert_eq!(with_proof, folders, "each crate Verus is run over, once");
        let contract = "#[cfg_attr(verus_keep_ghost, verus_verify)]\n\
                        #[cfg_attr(verus_keep_ghost, verus_spec(r =>\n\
                        \x20   ensures r == 1,\n\
                        ))]\n";
        for (source, bare) in [
            (format!("{contract}fn a() -> u8 {{\n    1\n}}\n"), None),
            (
                format!(
                    "impl A {{\n    {contract}    pub(crate) fn a(&self) -> u8 {{\n        1\n    }}\n}}\n"
                ),
                None,
            ),
            ("struct A(u8);\n\nconst B: u8 = 1;\n".to_string(), None),
            ("fn a() {}\n".to_string(), Some("fn a() {}")),
            (
                format!("{contract}fn a() -> u8 {{\n    1\n}}\n\npub fn b() {{}}\n"),
                Some("pub fn b() {}"),
            ),
            (format!("{contract}\nfn a() {{}}\n"), Some("fn a() {}")),
            (
                format!("{contract}#[inline]\nfn a() {{}}\n"),
                Some("fn a() {}"),
            ),
            (
                "#[cfg_attr(verus_keep_ghost, verus_verify)]\nfn a() {}\n".to_string(),
                Some("fn a() {}"),
            ),
            (
                "#[cfg_attr(kani, kani::requires((a,\n    b\n))]\npub(crate) const fn a() {}\n"
                    .to_string(),
                Some("pub(crate) const fn a() {}"),
            ),
            (
                "    ))]\n    unsafe fn a() {}\n".to_string(),
                Some("unsafe fn a() {}"),
            ),
            (
                format!("{contract}fn a() {{}}\n\npub(super) async fn b() {{}}\n"),
                Some("pub(super) async fn b() {}"),
            ),
            (
                "extern \"C\" fn a() {}\n".to_string(),
                Some("extern \"C\" fn a() {}"),
            ),
            (
                format!("/// A fn that is one.\n{contract}fn a() {{}}\n// fn b() {{}}\n"),
                None,
            ),
            ("type F = fn(u8) -> u8;\n".to_string(), None),
        ] {
            assert_eq!(bare_function(&source), bare, "{source}");
        }
        assert_eq!(for_verus_alone("firmware/ninep/src/layout.rs"), Some(true));
        assert_eq!(for_verus_alone("firmware/ninep/src/page.rs"), Some(false));
        assert_eq!(for_verus_alone("crates/records/src/steps.rs"), Some(false));
        assert_eq!(
            for_verus_alone("riscv-computer/system/src/tests.rs"),
            None,
            "declared under #[cfg(test)]"
        );

        let reader = "//! A reader.\n\
                      #[cfg(verus_keep_ghost)]\n\
                      use vstd::prelude::*;\n\
                      use crate::{\n\
                      \x20   A, B,\n\
                      };\n\
                      \n\
                      #[cfg_attr(verus_keep_ghost, verus_verify)]\n\
                      #[cfg_attr(verus_keep_ghost, verus_spec(r =>\n\
                      \x20   ensures r == 1,\n\
                      ))]\n\
                      pub(crate) fn a<'a>(\n\
                      \x20   b: &'a [u8],\n\
                      ) -> u8 {\n\
                      \x20   const C: u8 = 1;\n\
                      \x20   C\n\
                      }\n\
                      \n\
                      #[derive(Clone, Copy)]\n\
                      pub(crate) struct R<'a>(pub(crate) &'a [u8]);\n\
                      \n\
                      impl<'a> R<'a> {\n\
                      \x20   /// A method.\n\
                      \x20   #[cfg_attr(verus_keep_ghost, verus_spec(r =>\n\
                      \x20       ensures r == 1,\n\
                      \x20   ))]\n\
                      \x20   pub(crate) fn d(\n\
                      \x20       &self,\n\
                      \x20   ) -> u8 {\n\
                      \x20       1\n\
                      \x20   }\n\
                      }\n";
        assert_eq!(not_of_a_proved_file(reader), None);
        for (at, line) in [
            ("\n#[derive(", "const A: u8 = 1;\n"),
            (
                "\n#[derive(",
                "pub(crate) const SUM: fn(&[u8]) -> usize = |frame| frame.len();\n",
            ),
            ("\n#[derive(", "static A: u8 = 1;\n"),
            ("\n#[derive(", "macro_rules! def {\n    () => {};\n}\n"),
            ("\n#[derive(", "def!(fn, sum);\n"),
            ("\n#[derive(", "mod inner {\n    pub fn a() {}\n}\n"),
            ("\n#[derive(", "mod other;\n"),
            ("\n#[derive(", "type A = u8;\n"),
            (
                "\n#[derive(",
                "trait T {\n    fn a(&self) -> u8 {\n        1\n    }\n}\n",
            ),
            ("\n#[derive(", "enum E {\n    A,\n}\n"),
            ("\n#[derive(", "#[inline]\n"),
            ("\n#[derive(", "#[cfg(test)]\nmod tests;\n"),
            ("\n#[derive(", "pub use crate::a::*;\n"),
            ("    /// A method.", "    const A: u8 = 1;\n"),
            ("    /// A method.", "    type B = u8;\n"),
            ("    /// A method.", "    #[inline]\n"),
            ("    /// A method.", "    #[cfg(verus_keep_ghost)]\n"),
            ("    /// A method.", "    def!(fn, sum);\n"),
        ] {
            assert_eq!(reader.matches(at).count(), 1, "{at}");
            let with = reader.replacen(
                at,
                &format!(
                    "{at_}{line}{at}",
                    at_ = &at[..usize::from(at.starts_with('\n'))]
                ),
                1,
            );
            let first = line.lines().next().unwrap();
            assert_eq!(not_of_a_proved_file(&with), Some(first), "{line}");
        }
    }

    /// Each Python project under models/, and seL4's build tools' packages and U-Boot's for
    /// project #7 (riscv-computer/sel4-python, riscv-computer/board-firmware), pins its own
    /// dependencies to one version each, its Python to
    /// one release (`.python-version`) in the one series `requires-python` allows, and the rest in
    /// the uv.lock beside it (CLAUDE.md: "Pin every dependency version"). That the lock matches its
    /// pyproject.toml is held only where `uv sync --locked` runs, not here.
    #[test]
    fn every_python_dependency_is_pinned() {
        let mut projects = 0;
        let mut dirs: Vec<PathBuf> = fs::read_dir(root().join("models"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        for ours in [
            "riscv-computer/sel4-python",
            "riscv-computer/board-firmware",
        ] {
            let dir = root().join(ours);
            assert!(dir.join("pyproject.toml").is_file(), "no {}", dir.display());
            dirs.push(dir);
        }
        for dir in dirs {
            let file = dir.join("pyproject.toml");
            if !file.is_file() {
                continue;
            }
            projects += 1;
            let at = file.strip_prefix(root()).unwrap().display().to_string();
            let p = manifest(&file);
            let project = p["project"].as_table().unwrap();
            for dep in project["dependencies"].as_array().unwrap() {
                let dep = dep.as_str().unwrap();
                let pinned = dep.split_once("==").is_some_and(|(name, version)| {
                    !name.is_empty()
                        && !version.is_empty()
                        && !version.contains(['*', ',', ';', ' ', '<', '>', '='])
                });
                assert!(pinned, "{at}: {dep} is not pinned to one version");
            }
            let allowed = project["requires-python"].as_str().unwrap();
            let series = allowed
                .strip_prefix("==")
                .and_then(|s| s.strip_suffix(".*"))
                .unwrap_or_else(|| panic!("{at}: requires-python names one series, not {allowed}"));
            let release = fs::read_to_string(dir.join(".python-version"))
                .unwrap_or_else(|_| panic!("{at}: no .python-version beside it"));
            let release = release.trim();
            let one_release = release.starts_with(&format!("{series}."))
                && release.split('.').count() == 3
                && release.split('.').all(|n| n.parse::<u32>().is_ok());
            assert!(
                one_release,
                "{at}: .python-version names one release in {series}, not {release:?}"
            );
            assert!(dir.join("uv.lock").is_file(), "{at}: no uv.lock beside it");
        }
        assert!(
            projects >= 2,
            "found {projects} Python projects under models/ and riscv-computer/"
        );
    }

    /// The Pico enforcer's build script reads lab/limits.toml through crates/lab, so the safety
    /// path must not pull in the database or the catalogue.
    #[test]
    fn the_lab_crate_needs_only_serde_and_toml() {
        assert_eq!(runtime_dependencies("crates/lab"), ["serde", "toml"]);
    }

    /// Reading the records is parsing and checking; the database comes after, in the warehouse. The
    /// lab log is JSON, chained by sha256.
    #[test]
    fn parsing_records_needs_no_database() {
        assert!(runtime_dependencies("crates/warehouse").contains(&"duckdb".to_string()));
        assert_eq!(
            runtime_dependencies("crates/records"),
            ["serde", "serde_json", "sha2", "tentzhen-lab", "toml"]
        );
    }

    /// The enforcer's logic goes into the Pico's firmware, so it depends on nothing at run time,
    /// and its build script reads the limits through crates/lab alone.
    #[test]
    fn the_enforcer_depends_on_nothing_at_run_time() {
        assert_eq!(
            runtime_dependencies("firmware/enforcer"),
            Vec::<String>::new()
        );
        assert_eq!(
            dependencies_of("firmware/enforcer", "build-dependencies"),
            ["sha2", "tentzhen-lab"]
        );
    }

    /// The pump guard's pump side goes into a partition on seL4, so it depends on nothing at all.
    #[test]
    fn the_pump_guard_depends_on_nothing() {
        for kind in ["dependencies", "build-dependencies", "dev-dependencies"] {
            assert_eq!(
                dependencies_of("firmware/pump-guard", kind),
                Vec::<String>::new(),
                "{kind}"
            );
        }
    }

    /// 9P's messages go into partitions on seL4, so their crate depends on nothing at all.
    #[test]
    fn the_9p_messages_depend_on_nothing() {
        for kind in ["dependencies", "build-dependencies", "dev-dependencies"] {
            assert_eq!(
                dependencies_of("firmware/ninep", kind),
                Vec::<String>::new(),
                "{kind}"
            );
        }
    }

    /// The console goes into a partition on seL4, which holds the serial port: its crate
    /// depends on 9P's messages and nothing else.
    #[test]
    fn the_console_depends_on_the_9p_messages_alone() {
        assert_eq!(
            dependencies_of("firmware/console", "dependencies"),
            ["tentzhen-ninep"]
        );
        for kind in ["build-dependencies", "dev-dependencies"] {
            assert_eq!(
                dependencies_of("firmware/console", kind),
                Vec::<String>::new(),
                "{kind}"
            );
        }
    }

    /// The first thing in a Rust source that tells Verus to take something without proving
    /// it, or shows Verus something the other compilers are not given, or that this list does
    /// not know: an assumption that is not Kani's, an admission, an axiom, anything put
    /// outside verification, a use of Verus's builtins by name, an argument to
    /// `verus_verify`, an attribute of Verus's but the two the crate has (`opaque`, which
    /// hides a definition from the prover, and `rlimit(100)`, which gives it more room), and
    /// a thing kept for Verus alone, or from Verus alone, but its library's names, the three
    /// modules that only it reads (the layout, the specification and the lemmas) and their
    /// names where the reader uses them, and the attributes that are contracts.
    /// It is a list: it does not show that Verus has no other way.
    fn unproved(source: &str) -> Option<&'static str> {
        let ours = source.matches("assume(").count() - source.matches("kani::assume(").count();
        if ours > 0 {
            return Some("assume(");
        }
        let words = [
            "assume_",
            "admit(",
            "axiom",
            "external",
            "verus_builtin",
            "not(verus_keep_ghost",
        ];
        if let Some(word) = words.into_iter().find(|word| source.contains(word)) {
            return Some(word);
        }
        // The name Verus alone sets is written in two forms and no other, each held below to
        // what follows it: an attribute's line of its own, and the start of a `cfg_attr`.
        let forms = source.matches("#[cfg(verus_keep_ghost)]\n").count()
            + source.matches("#[cfg_attr(verus_keep_ghost, ").count();
        if source.matches("verus_keep_ghost").count() != forms {
            return Some("verus_keep_ghost");
        }
        let after = |mark: &'static str, allowed: &[&str]| {
            source
                .split(mark)
                .skip(1)
                .any(|rest| !allowed.iter().any(|a| rest.starts_with(a)))
                .then_some(mark)
        };
        after("verus_verify", &[")]"])
            .or_else(|| after("verifier::", &["opaque]", "rlimit(100))]"]))
            .or_else(|| {
                after(
                    "cfg_attr(verus_keep_ghost, ",
                    &["verus_verify)]", "verus_spec(", "verifier::rlimit(100))]"],
                )
            })
            .or_else(|| {
                after(
                    "#[cfg(verus_keep_ghost)]\n",
                    &[
                        "use vstd::prelude::*;\n",
                        "    use vstd::prelude::*;\n",
                        "use crate::layout::*;\n",
                        "use crate::spec::*;\n",
                        "mod layout;\n",
                        "mod lemmas;\n",
                        "mod spec;\n",
                    ],
                )
            })
    }

    /// A proof by Verus of a crate's reader, as [`kept_apart`] holds it.
    struct Proof {
        /// Its entry in the trusted base's `[[proved]]`, and that entry's claim.
        id: &'static str,
        claim: &'static str,
        /// The trusted entry for its layout.
        layout: &'static str,
        folder: &'static str,
        /// What the theorem and the contract on `read` are read against, as `layout.rs` begins to
        /// define each.
        defines: &'static [&'static str],
        /// What the statements in `layout.rs` name of what the proof's files define.
        states: &'static [&'static str],
    }

    /// What is trusted is kept apart from what is proof, which is counted apart
    /// (trusted-base.toml, `[count]`). The layout's file is the layout's entry, and no proof's;
    /// the reader's file is the proved code, and the specification and the lemmas its proof. What
    /// the theorem and the contract on `read` are read against is defined in the layout's file,
    /// before its first statement, and those definitions use no function that a proof's file
    /// defines; the statements use the ones they are about. A proof's file defines no type.
    fn kept_apart(proof: &Proof) {
        let base = manifest(&root().join("trusted-base.toml"));
        let list = |value: &Value| -> Vec<String> {
            let list = value.as_array().unwrap().iter();
            list.map(|f| f.as_str().unwrap().to_string()).collect()
        };
        let with_id = |table: &str, id: &str| -> Value {
            let entries = base[table].as_array().unwrap();
            let entry = entries.iter().find(|e| e["id"].as_str() == Some(id));
            entry
                .unwrap_or_else(|| panic!("no {id} in {table}"))
                .clone()
        };
        let file = |name: &str| format!("{}/{name}", proof.folder);
        let entry = with_id("entry", proof.layout);
        assert_eq!(list(&entry["code"]), [file("layout.rs")]);
        let proved = with_id("proved", proof.id);
        assert_eq!(proved["claim"].as_str(), Some(proof.claim));
        assert_eq!(list(&proved["rests_on"]), [proof.layout, "verus"]);
        assert_eq!(list(&proved["code"]), [file("reader.rs")]);
        assert_eq!(list(&proved["proof"]), [file("spec.rs"), file("lemmas.rs")]);
        let text = |name: &str| fs::read_to_string(root().join(file(name))).unwrap();
        let (layout, spec, lemmas) = (text("layout.rs"), text("spec.rs"), text("lemmas.rs"));
        let (definitions, statements) = layout.split_once("proof fn ").unwrap();
        for defined in proof.defines {
            assert_eq!(definitions.matches(defined).count(), 1, "{defined}");
        }
        let word = |ch: char| !(ch.is_alphanumeric() || ch == '_');
        let of_proof: BTreeSet<&str> = [&spec, &lemmas]
            .into_iter()
            .flat_map(|file| file.split("spec fn ").skip(1))
            .map(|rest| rest.split(word).next().unwrap())
            .collect();
        assert!(of_proof.len() >= 30 && of_proof.contains("s_read"));
        let used = |text: &str| -> Vec<String> {
            let code = text.lines().filter(|l| !l.trim_start().starts_with("//"));
            let words: BTreeSet<&str> = code.flat_map(|l| l.split(word)).collect();
            let used = words.into_iter().filter(|w| of_proof.contains(w));
            used.map(str::to_string).collect()
        };
        assert_eq!(used(definitions), [""; 0]);
        assert_eq!(used(statements), proof.states);
        for file in [&spec, &lemmas] {
            let types = ["struct ", "enum ", "type ", "trait ", "impl ", "impl<"];
            let defines = |l: &&str| {
                let l = l.trim_start();
                let l = l.strip_prefix("pub ").unwrap_or(l);
                types.iter().any(|t| l.starts_with(t))
            };
            assert_eq!(file.lines().find(defines), None);
        }
    }

    /// Every proof the trusted base lists is held by a test of its own, which names it here.
    #[test]
    fn each_proof_is_held_by_a_test() {
        let base = manifest(&root().join("trusted-base.toml"));
        let proved = base["proved"].as_array().unwrap().iter();
        let ids: Vec<&str> = proved.map(|p| p["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["nine-p-reader", "dock-reader"]);
    }

    /// The Quality Gate's Kani step for 9P's messages runs in parts, and each harness the crate
    /// has, in whichever of its files, is named in one part, once. The step counts a summary of
    /// satisfied covers for each harness its part names, so one that reaches none of its covers,
    /// or has none, fails it. And the gate runs the crate's one ignored test, which
    /// holds the tests' frames to Plan 9's own C, and fails unless one test ran. And its Verus
    /// step runs its makers' build of the release it names, held to a sha256, over the crate
    /// under the edition Cargo builds it under, and passes on one count alone, which the spec
    /// and the README give as the gate has it. The crate has none of what [`unproved`] lists,
    /// and what the proof is read for, the proved function, `size`, the theorem and its
    /// corollary, is in the crate word for word as it is here, each in the file it is counted
    /// in. And what is trusted is kept apart from what is proof.
    #[test]
    fn the_gate_runs_every_check_of_the_9p_messages() {
        let mut files: Vec<PathBuf> = fs::read_dir(root().join("firmware/ninep/src"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        let names: Vec<_> = files.iter().map(|f| f.file_name().unwrap()).collect();
        assert_eq!(
            names,
            [
                "channel.rs",
                "layout.rs",
                "lemmas.rs",
                "lib.rs",
                "page.rs",
                "reader.rs",
                "serve.rs",
                "spec.rs"
            ]
        );
        let source: String = files
            .iter()
            .map(|file| fs::read_to_string(file).unwrap())
            .collect();
        let marked = |mark: &str| {
            source
                .lines()
                .filter(|l| l.trim().starts_with(mark))
                .count()
        };
        let harnesses = marked("#[kani::proof");
        assert!(harnesses >= 23);
        assert_eq!(marked("#[ignore"), 1);
        let gate = fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        let kani = "        env:
          HARNESSES: ${{ matrix.harnesses }}
        run: |
          set -o pipefail
          read -ra names <<< \"$HARNESSES\"
          cargo kani -p tentzhen-ninep --exact \"${names[@]/#/--harness=}\" | tee \"$RUNNER_TEMP/kani-ninep.txt\"
          awk -v asked=\"${#names[@]}\" '/cover properties satisfied/ { n++; if ($2 != $4) bad = 1 }
               END { if (bad || n != asked) exit 1 }' \"$RUNNER_TEMP/kani-ninep.txt\"
";
        assert!(gate.contains(kani), "the gate lacks:\n{kani}");
        // Each file's harnesses are in its module `checks`, and lib.rs's in the crate's own.
        let mut has = Vec::new();
        for file in &files {
            let text = fs::read_to_string(file).unwrap();
            let module = match file.file_stem().unwrap().to_str().unwrap() {
                "lib" => String::new(),
                name => format!("{name}::"),
            };
            let mut lines = text.lines();
            while let Some(line) = lines.next() {
                if line.trim().starts_with("#[kani::proof") {
                    let name = lines
                        .find_map(|l| l.trim().strip_prefix("fn "))
                        .and_then(|l| l.split('(').next())
                        .unwrap();
                    has.push(format!("{module}checks::{name}"));
                }
            }
        }
        assert_eq!(has.len(), harnesses);
        let jobs = jobs(&gate);
        let (_, parts) = jobs.iter().find(|(n, _)| n == "kani-ninep").unwrap();
        let mut asked: Vec<String> = parts
            .lines()
            .filter_map(|l| l.strip_prefix("              "))
            .filter(|l| l.contains("checks::") && !l.contains(' '))
            .map(str::to_string)
            .collect();
        has.sort();
        asked.sort();
        assert_eq!(asked, has, "each harness is in one part, once");
        assert!(parts.contains(kani), "the parts are the step's");
        let ignored = "        run: |
          set -o pipefail
          cargo test --locked -p tentzhen-ninep -- --ignored | tee \"$RUNNER_TEMP/ninep-plan9.txt\"
          grep -q '^test result: ok. 1 passed; 0 failed; 0 ignored' \"$RUNNER_TEMP/ninep-plan9.txt\"
";
        assert!(gate.contains(ignored), "the gate lacks:\n{ignored}");
        // Verus's count would pass a thing it was told to take unproved, and a function that
        // Verus is shown and the other compilers are not, so the crate has none of what
        // `unproved` lists: its only `assume(`s are Kani's, in the harnesses.
        assert_eq!(unproved(&source), None);
        for (told, word) in [
            ("proof fn a() {\n    assume(false);\n}\n", "assume("),
            ("proof fn a() {\n    assume_(false);\n}\n", "assume_"),
            ("pub assume_specification[ a ]() -> u8;\n", "assume_"),
            ("proof fn a() {\n    admit();\n}\n", "admit("),
            ("pub broadcast axiom fn a()\n    ensures false;\n", "axiom"),
            ("#[verifier::external_body]\nfn a() {}\n", "external"),
            (
                "#[cfg_attr(verus_keep_ghost, verifier::external)]\n",
                "external",
            ),
            ("    verus_builtin::ensures(false);\n", "verus_builtin"),
            (
                "#[cfg(not(verus_keep_ghost))]\nfn a() {}\n",
                "not(verus_keep_ghost",
            ),
            (
                "#[cfg_attr(verus_keep_ghost, verus_verify(spinoff_prover))]\n",
                "verus_verify",
            ),
            (
                "#[verifier::exec_allows_no_decreases_clause]\n",
                "verifier::",
            ),
            ("#[verifier::rlimit(100)]\n", "verifier::"),
            (
                "#[cfg_attr(verus_keep_ghost, allow(unused))]\n",
                "cfg_attr(verus_keep_ghost, ",
            ),
            (
                "#[cfg(verus_keep_ghost)]\nfn read() {}\n",
                "#[cfg(verus_keep_ghost)]\n",
            ),
            (
                "#[cfg(verus_keep_ghost)]\nverus! {\n",
                "#[cfg(verus_keep_ghost)]\n",
            ),
            (
                "#[cfg(all(verus_keep_ghost))]\nfn read() {}\n",
                "verus_keep_ghost",
            ),
            (
                "#[cfg(not(any(verus_keep_ghost)))]\nfn read() {}\n",
                "verus_keep_ghost",
            ),
            (
                "#[cfg(verus_keep_ghost)] // for Verus\nuse vstd::prelude::*;\n",
                "verus_keep_ghost",
            ),
            (
                "#![cfg(verus_keep_ghost)]\nuse vstd::prelude::*;\n",
                "verus_keep_ghost",
            ),
            (
                "#[cfg_attr(any(verus_keep_ghost), verus_verify)]\n",
                "verus_keep_ghost",
            ),
            ("// Under verus_keep_ghost alone.\n", "verus_keep_ghost"),
            (
                "#[cfg(verus_keep_ghost)]\nmod reader;\n",
                "#[cfg(verus_keep_ghost)]\n",
            ),
        ] {
            assert_eq!(unproved(told), Some(word), "{told}");
        }
        for kept in [
            "    kani::assume(len <= 8);\n",
            "#[cfg(verus_keep_ghost)]\nuse vstd::prelude::*;\n",
            "mod kind {\n    #[cfg(verus_keep_ghost)]\n    use vstd::prelude::*;\n",
            "#[cfg(verus_keep_ghost)]\nuse crate::layout::*;\n",
            "#[cfg(verus_keep_ghost)]\nuse crate::spec::*;\n",
            "#[cfg(verus_keep_ghost)]\nmod layout;\n",
            "#[cfg(verus_keep_ghost)]\nmod lemmas;\n",
            "#[cfg(verus_keep_ghost)]\nmod spec;\n",
            "#[cfg_attr(verus_keep_ghost, verus_verify)]\n",
            "#[cfg_attr(verus_keep_ghost, verus_spec(r =>\n    ensures r == 1,\n))]\n",
            "#[cfg_attr(verus_keep_ghost, verifier::rlimit(100))]\n",
            "#[verifier::opaque]\n",
        ] {
            assert_eq!(unproved(kept), None, "{kept}");
        }
        // The count is of things Verus checked, whatever they say: a contract or a theorem
        // made to say less is counted the same. So what the proof is read for is held here
        // word for word, and a change to it shows in this test: the function that is proved
        // and the one call of it that `Message::read` is, the theorem, and its corollary.
        for held in [
            "impl<'a> Message<'a> {
    /// Reads the message that `frame` is, and its tag. It is one call of the function Verus
    /// proves, `read`, and carries no contract itself.
    pub fn read(frame: &'a [u8]) -> Result<(u16, Self), Refused> {
        read(frame)
    }
",
            "#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_read(frame@) {
            Ok((tag, message)) => r is Ok && r->Ok_0.0 == tag && message_view(r->Ok_0.1) == message,
            Err(e) => r is Err && r->Err_0 == e,
        },
))]
pub(crate) fn read<'a>(frame: &'a [u8]) -> Result<(u16, Message<'a>), Refused> {
    let (kind, tag, mut r) = header(frame)?;
    let message = fields(kind, &mut r)?;
    r.end()?;
    Ok((tag, message))
}
",
            "#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_u32(start@) {
            Ok((size, _)) => if size >= HEADER { r == Ok::<usize, Refused>(size as usize) } else { r == Err::<usize, Refused>(Refused::Size) },
            Err(e) => r == Err::<usize, Refused>(e),
        },
))]
pub fn size(start: &[u8]) -> Result<usize, Refused> {
    let mut r = Reader(start);
    let size = r.u32()?;
    match usize::try_from(size) {
        Ok(size) if size >= HEADER => Ok(size),
        _ => Err(Refused::Size),
    }
}
",
            "pub proof fn a_frame_is_read_as_the_message_it_is(f: Seq<u8>, tag: u16, m: MessageV)
    ensures
        s_read(f) == Ok::<(u16, MessageV), Refused>((tag, m)) <==> (wf(m) && f.len() <= 0xffff_ffff
            && f == frame(tag, m)),
{
",
            "pub proof fn a_frame_is_one_message_s(tag: u16, m: MessageV, other_tag: u16, other: MessageV)
    requires
        wf(m),
        wf(other),
        frame(tag, m).len() <= 0xffff_ffff,
        frame(tag, m) == frame(other_tag, other),
    ensures
        tag == other_tag,
        m == other,
{
",
        ] {
            assert_eq!(source.matches(held).count(), 1, "the crate is to have, once:\n{held}");
        }
        // Each is in the file it is counted in: the method in code that nothing proves, the
        // proved function and `size` in the reader's file, and the theorem and its corollary
        // in the layout's, which is trusted.
        let text = |name: &str| fs::read_to_string(root().join("firmware/ninep/src").join(name));
        let (lib, reader) = (text("lib.rs").unwrap(), text("reader.rs").unwrap());
        let layout = text("layout.rs").unwrap();
        for (file, begins) in [
            (
                &lib,
                "    pub fn read(frame: &'a [u8]) -> Result<(u16, Self), Refused> {\n",
            ),
            (&reader, "\npub(crate) fn read<'a>(frame: &'a [u8]) -> "),
            (
                &reader,
                "\npub fn size(start: &[u8]) -> Result<usize, Refused> {\n",
            ),
            (
                &layout,
                "\npub proof fn a_frame_is_read_as_the_message_it_is(",
            ),
            (&layout, "\npub proof fn a_frame_is_one_message_s("),
        ] {
            assert_eq!(file.matches(begins).count(), 1, "{begins}");
        }
        kept_apart(&Proof {
            id: "nine-p-reader",
            claim: "nine-p-proved",
            layout: "nine-p-layout",
            folder: "firmware/ninep/src",
            defines: &[
                "\npub struct NamesV {\n",
                "\npub struct QidsV {\n",
                "\npub enum MessageV {\n",
                "\npub open(crate) spec fn names_view(",
                "\npub open(crate) spec fn qids_view(",
                "\npub open spec fn message_view(",
                "\npub open spec fn names_are(",
                "\npub open spec fn wf(",
                "\npub open spec fn frame(",
            ],
            states: &["s_read", "s_u32"],
        });
        // Verus: its makers' build of the release the gate names, held to a sha256, run over the
        // crate under the edition Cargo builds it under, and nothing passes but one count
        // verified with none failed. The spec gives that count once, as the gate has it.
        let verus = verus_version();
        let before = "          grep -qx 'verification results:: ";
        let after = " verified, 0 errors' \"$RUNNER_TEMP/verus-ninep.txt\"\n";
        let (_, rest) = gate
            .split_once(before)
            .expect("the gate holds Verus's count");
        let (count, _) = rest
            .split_once(after)
            .expect("the gate holds Verus's count");
        assert!(count.parse::<u32>().is_ok_and(|n| n > 0), "{count:?}");
        let workspace = fs::read_to_string(root().join("Cargo.toml")).unwrap();
        let (_, rest) = workspace
            .split_once("\nedition = \"")
            .expect("the workspace names its edition");
        let (edition, _) = rest.split_once('"').unwrap();
        let ninep = fs::read_to_string(root().join("firmware/ninep/Cargo.toml")).unwrap();
        assert!(ninep.contains("\nedition.workspace = true\n"));
        let step = format!(
            "        env:
          VERUS: {verus}
        run: |
          set -o pipefail
          rustup toolchain install 1.96.0 --profile minimal
          f=\"$RUNNER_TEMP/verus-$VERUS-x86-linux.zip\"
          curl -sSfL -o \"$f\" \"https://github.com/verus-lang/verus/releases/download/release/$VERUS/verus-$VERUS-x86-linux.zip\"
          echo \"f6f4f5d08e07d3e1ad721d775bda5ba96b9dd0c73b48fc17f2e071866fbd01c0  $f\" | sha256sum -c -
          unzip -q \"$f\" -d \"$RUNNER_TEMP/verus\"
          \"$RUNNER_TEMP/verus/verus-x86-linux/verus\" --crate-type=lib --edition={edition} firmware/ninep/src/lib.rs 2>&1 | tee \"$RUNNER_TEMP/verus-ninep.txt\"
{before}{count}{after}"
        );
        assert!(gate.contains(&step), "the gate lacks:\n{step}");
        let spec = fs::read_to_string(root().join("docs/riscv-computer.md")).unwrap();
        let last = format!("\"{count} verified, 0 errors\"");
        assert_eq!(
            spec.matches(&last).count(),
            1,
            "docs/riscv-computer.md is to give Verus's last line once, as {last}"
        );
        assert_eq!(spec.matches(" verified, 0 errors").count(), 1);
        let readme = fs::read_to_string(root().join("riscv-computer/README.md")).unwrap();
        assert!(
            readme.contains(&last),
            "riscv-computer/README.md is to give Verus's last line, {last}"
        );
        let run = format!("verus --crate-type=lib --edition={edition} firmware/ninep/src/lib.rs");
        assert!(
            readme.contains(&run),
            "riscv-computer/README.md is to run Verus as the gate does: {run}"
        );
    }

    /// What the dock says goes into a partition on seL4 at one end and a microcontroller at the
    /// other, so its crate depends on nothing at all.
    #[test]
    fn the_dock_depends_on_nothing() {
        for kind in ["dependencies", "build-dependencies", "dev-dependencies"] {
            assert_eq!(
                dependencies_of("firmware/dock", kind),
                Vec::<String>::new(),
                "{kind}"
            );
        }
    }

    /// A Rust file with its lines trimmed and joined, and without those that are only a comment.
    fn code_of(path: &str) -> String {
        let text = fs::read_to_string(root().join(path)).unwrap();
        let lines = text.lines().map(str::trim);
        lines
            .filter(|l| !l.starts_with("//"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// What keeps the radio off in each of the Pico's programs (docs/machine-dock.md, "A Pico 2 W as
    /// the adapter"). The code at `path` drives the pin that feeds the radio's switches low in
    /// `first`, before it does anything else, keeps it as `kept`, and never names it again. It
    /// names none of the radio's other pins, and neither it nor the crates of `logic` it runs bring in
    /// another file's bytes. The workspace depends on no driver of the radio's. The radio's chip
    /// starts only with a program of its own, and the linker gives ours less room than that takes.
    /// The gate builds them from the lockfile read here. Gives the code at `path`. Not seen: what
    /// the chip's library writes to a pin by itself.
    fn radio_is_off_first_in(
        path: &str,
        (first, lets): (&str, usize),
        kept: &str,
        logic: &[&str],
    ) -> String {
        let locked = manifest(&root().join("pico/Cargo.lock"));
        let locked: Vec<&str> = locked["package"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap())
            .collect();
        assert!(locked.contains(&"rp235x-hal"));
        for of in [
            "cyw",
            "wifi",
            "wlan",
            "bluetooth",
            "bt-hci",
            "trouble",
            "smoltcp",
        ] {
            let found: Vec<_> = locked.iter().filter(|name| name.contains(of)).collect();
            assert!(found.is_empty(), "the lockfile has {found:?}");
        }

        let main = code_of(path);
        let low =
            format!("let {kept} = pins.gpio23.into_push_pull_output_in_state(PinState::Low);");
        let (before, after) = main
            .split_once(low.as_str())
            .expect("the program drives the radio's switch low");
        let (_, before) = before.split_once(first).expect("it has that function");
        assert_eq!(
            before.matches("let ").count(),
            lets,
            "more than the chip and its pins comes before the radio's switch: {before}"
        );
        assert!(!after.contains("gpio23"));
        for pin in ["24", "25", "29"] {
            assert!(
                !main.to_lowercase().contains(&format!("gpio{pin}")),
                "{pin}"
            );
        }
        let logic: String = logic.iter().map(|path| code_of(path)).collect();
        assert!(
            !logic
                .replace("#![forbid(unsafe_code)]", "")
                .contains("unsafe")
        );
        for text in [&main, &logic] {
            for way in ["include", "asm!", "extern", "#[path"] {
                assert!(!text.contains(way), "{way}");
            }
        }

        let script = fs::read_to_string(root().join("pico/line-adapter/rp235x_riscv.x")).unwrap();
        assert_eq!(script.matches("ORIGIN = ").count(), 2);
        assert!(script.contains("    FLASH : ORIGIN = 0x20000000, LENGTH = 64K\n"));
        let gate = fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        assert!(gate.contains(
            "          cd pico\n          cargo fmt --check\n          cargo clippy --release \
             --locked -- -D warnings\n          cargo build --release --locked\n"
        ));
        main
    }

    /// The crates of a program of the Pico's, and of the crate it runs.
    fn depend_on_these_alone<const N: usize>(crates: [(&str, Vec<&str>); N]) {
        for (dir, on) in crates {
            assert_eq!(dependencies_of(dir, "dependencies"), on, "{dir}");
            assert_eq!(
                dependencies_of(dir, "build-dependencies"),
                Vec::<String>::new(),
                "{dir}"
            );
        }
    }

    /// The adapter's radio stays off ([`radio_is_off_first_in`]). Its program only reads the pin
    /// after it is low, and has no unsafe code but the attribute that places what the boot ROM
    /// reads.
    #[test]
    fn the_line_adapter_has_no_radio_in_it() {
        depend_on_these_alone([
            (
                "pico/line-adapter",
                vec![
                    "embedded-hal",
                    "nb",
                    "rp235x-hal",
                    "tentzhen-line-adapter",
                    "usb-device",
                ],
            ),
            ("firmware/line-adapter", vec!["usb-device", "usbd-serial"]),
        ]);
        for dir in ["pico/line-adapter", "firmware/line-adapter"] {
            assert_eq!(
                dependencies_of(dir, "dev-dependencies"),
                Vec::<String>::new(),
                "{dir}"
            );
        }
        let main = radio_is_off_first_in(
            "pico/line-adapter/src/main.rs",
            ("fn main() -> !", 3),
            "radio",
            &[
                "firmware/line-adapter/src/lib.rs",
                "firmware/line-adapter/src/ports.rs",
            ],
        );
        assert_eq!(main.matches("Gpio23").count(), 2, "its type and its import");
        // The pin is where it is kept, where it is read and where it is given to what keeps it.
        for once in [
            "radio: Pin<Gpio23, FunctionSioOutput, PullDown>,",
            "fn radio_off(&mut self) -> bool { self.radio.as_input().is_low().unwrap_or(false) }",
            "let mut rest = Pins { timer, radio, told: ",
        ] {
            assert_eq!(main.matches(once).count(), 1, "{once}");
        }
        let named = main.to_lowercase().matches("radio").count();
        assert_eq!(named, 5, "nothing else names it");
        assert_eq!(main.matches("unsafe").count(), 1);
    }

    /// So does the radio of the machine's end, and of the trial of it. The chip's setup, which both
    /// have, drives the pin low in `wires` and never touches it again, and each program calls that
    /// before anything else, but that the trial first looks at the lights' two pins, and drives
    /// none: taking the pins resets them all, so a light left on could not be seen after. Between
    /// two runs the trial is a line adapter, and the radio's pin can only be read then. The unsafe
    /// code is five writes of a number to a register, of the clocks' and the watchdog's; in the
    /// trial, those of the words the boot ROM reads, the piece of memory that is kept through a
    /// start, and the watchdog taken again to start it anew; and in each program the attribute that
    /// places what the boot ROM reads.
    #[test]
    fn the_controller_has_no_radio_in_it() {
        depend_on_these_alone([
            (
                "pico/controller",
                vec!["embedded-hal", "nb", "rp235x-hal", "tentzhen-controller"],
            ),
            (
                "pico/controller-trial",
                vec![
                    "controller",
                    "nb",
                    "rp235x-hal",
                    "tentzhen-controller",
                    "tentzhen-controller-trial",
                    "tentzhen-line-adapter",
                    "usb-device",
                ],
            ),
            ("firmware/controller", vec!["tentzhen-dock"]),
            (
                "firmware/controller-trial",
                vec![
                    "tentzhen-controller",
                    "tentzhen-dock",
                    "tentzhen-line-adapter",
                ],
            ),
        ]);
        let chip = radio_is_off_first_in(
            "pico/controller/src/lib.rs",
            ("pub fn wires(", 1),
            "radio",
            &[
                "firmware/controller/src/lib.rs",
                "firmware/controller/src/slider.rs",
                "firmware/controller-trial/src/lib.rs",
                "firmware/controller-trial/src/between.rs",
                "firmware/controller-trial/src/kept.rs",
                "firmware/controller-trial/src/found.rs",
            ],
        );
        assert_eq!(
            chip.matches("Gpio23").count(),
            3,
            "its types and its import"
        );
        // Where it is kept with a controller and with none, and where the second is made of the
        // first, which only gives it to be read.
        let kept = "radio: Pin<Gpio23, FunctionSioOutput, PullDown>, }";
        assert_eq!(chip.matches(kept).count(), 2);
        for once in [
            "pump: pins.gpio13, radio, }",
            "radio: self.radio, }; (joined(self.tx, self.rx, self.cts), idle)",
            "pub fn radio_off(&mut self) -> bool { self.radio.as_input().is_low().unwrap_or(false) }",
        ] {
            assert_eq!(chip.matches(once).count(), 1, "{once}");
        }
        assert_eq!(chip.to_lowercase().matches("radio").count(), 8);
        for write in [
            "unsafe { w.count().bits(cycles) }",
            "unsafe { w.load().bits(COUNTS) }",
            "unsafe { w.div().bits(0xaa00 + 8) }",
            "unsafe { w.proc0_cycles().bits(CYCLES) }",
            "unsafe { w.bits(0x01ff_ffff); w.rosc().clear_bit(); w.xosc().clear_bit() }",
        ] {
            assert_eq!(chip.matches(write).count(), 1, "{write}");
        }
        assert_eq!(chip.matches("unsafe").count(), 5);

        let look = "let lit = left(&chip.SIO, &chip.PADS_BANK0, &mut chip.RESETS); ";
        for (path, look, unsafes) in [
            ("pico/controller/src/main.rs", "", 1),
            ("pico/controller-trial/src/main.rs", look, 4),
        ] {
            let main = code_of(path);
            let (_, begins) = main.split_once("fn main() -> ! { ").expect("it has a main");
            let first = "let mut chip = hal::pac::Peripherals::take().unwrap(); ";
            let first = begins
                .strip_prefix(first)
                .or_else(|| begins.strip_prefix(&first.replace("hal::", "")));
            let first = first.expect("it takes the chip first");
            let wires = format!("{look}let wires = wires(");
            assert!(first.starts_with(&wires), "{path}: {first:.120}");
            // A pin by its number: only in the look, and only for whether it can be read.
            let looks = usize::from(!look.is_empty());
            assert_eq!(main.matches(".gpio(").count(), looks, "{path}");
            assert_eq!(main.matches("LIGHTS").count(), 2 * looks, "{path}");
            assert_eq!(main.matches("steal").count(), looks, "{path}");
            for once in [
                "const LIGHTS: [usize; 2] = [12, 13];",
                "pads.gpio(pin).modify(|_, w| w.ie().set_bit());",
                "let watchdog = unsafe { pac::WATCHDOG::steal() };",
            ] {
                assert_eq!(main.matches(once).count(), looks, "{path}: {once}");
            }
            for pin in ["23", "24", "25", "29"] {
                let main = main.to_lowercase();
                assert!(!main.contains(&format!("gpio{pin}")), "{path}: {pin}");
            }
            let reads = "fn radio_off(&mut self) -> bool { self.idle.radio_off() }";
            assert_eq!(main.matches(reads).count(), looks, "{path}");
            let named = main.to_lowercase().matches("radio").count();
            assert_eq!(named, 2 * looks, "{path}");
            assert_eq!(main.matches("unsafe").count(), unsafes, "{path}");
            for way in ["include", "asm!", "extern", "#[path"] {
                assert!(!main.contains(way), "{path}: {way}");
            }
        }
        for build in ["pico/controller/build.rs", "pico/controller-trial/build.rs"] {
            let build = code_of(build);
            assert!(build.contains("let script = \"../line-adapter/rp235x_riscv.x\";"));
        }
        // The made-up chip that its tests have, which nothing here reads, is in no program.
        for of in ["", "controller/", "controller-trial/", "line-adapter/"] {
            let manifest = fs::read_to_string(root().join(format!("pico/{of}Cargo.toml"))).unwrap();
            assert!(!manifest.contains("made-up"), "pico/{of}");
        }
    }

    /// The trial of what the chip's memory still holds keeps its radio off too
    /// ([`radio_is_off_first_in`]), and the radio's switch is the one pin it names. It has no USB,
    /// no line and no clocks' setup: the crates it is built on are the chip's library and the
    /// trial's own, which depends on nothing. What it fills is all of the chip's memory that the
    /// linker gives it none of: the linker's script is the line adapter's but for 4 kB where that
    /// has 448, and the fill begins where those 4 kB end and ends where the memory does. Its
    /// unsafe code is the attribute that places what the boot ROM reads, the memory it fills taken
    /// as words, the words written to the watchdog's registers, and the register that says what a
    /// start by the watchdog starts again. The program's text is held whole, so nothing can be put
    /// beside those, and so is the line that names the script to the linker. Not seen here: that
    /// the linker then finds this script before any other of that name, which the program built
    /// shows (its stack's top is where the fill begins), and which no test reads.
    #[test]
    fn the_memory_trial_has_no_radio_in_it() {
        depend_on_these_alone([
            (
                "pico/memory-trial",
                vec!["embedded-hal", "rp235x-hal", "tentzhen-memory-trial"],
            ),
            ("firmware/memory-trial", vec![]),
        ]);
        for dir in ["pico/memory-trial", "firmware/memory-trial"] {
            assert_eq!(
                dependencies_of(dir, "dev-dependencies"),
                Vec::<String>::new(),
                "{dir}"
            );
            let manifest = fs::read_to_string(root().join(dir).join("Cargo.toml")).unwrap();
            assert!(!manifest.contains("made-up"), "{dir}");
        }
        let main = radio_is_off_first_in(
            "pico/memory-trial/src/main.rs",
            ("fn main() -> !", 3),
            "_radio",
            &["firmware/memory-trial/src/lib.rs"],
        );
        assert_eq!(main.to_lowercase().matches("radio").count(), 1);
        // The pins' type, the chip's half of them, and the radio's switch.
        assert_eq!(main.to_lowercase().matches("gpio").count(), 3);
        for none in ["usb", "uart", "clocks", "pll", "timer", "steal"] {
            assert!(!main.to_lowercase().contains(none), "{none}");
        }
        // The whole of it, without its comments: what ran on the Pico (record
        // 2027-01-01-pico2w-memory-trial) did nothing that is not here.
        let whole = " #![no_std] #![no_main]  use embedded_hal::digital::PinState; use rp235x_hal as hal; use tentzhen_memory_trial::{FILLED, HAS_FILLED, Then, WORDS, fill, kept};  #[unsafe(link_section = \".start_block\")] #[used] static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();  #[panic_handler] fn panic(_: &core::panic::PanicInfo) -> ! { loop { core::hint::spin_loop(); } }  #[hal::entry] fn main() -> ! { let mut chip = hal::pac::Peripherals::take().unwrap(); let sio = hal::Sio::new(chip.SIO); let pins = hal::gpio::Pins::new( chip.IO_BANK0, chip.PADS_BANK0, sio.gpio_bank0, &mut chip.RESETS, ); let _radio = pins.gpio23.into_push_pull_output_in_state(PinState::Low);  let watchdog = chip.WATCHDOG; let has_filled = watchdog.scratch0().read().bits() == HAS_FILLED; let words = unsafe { core::slice::from_raw_parts_mut(FILLED.0 as *mut u32, WORDS as usize) }; let then = match has_filled { false => { fill(words, FILLED.0); Then::Again } true => Then::Loader { kept: kept(words, FILLED.0), }, };  let registers = [ watchdog.scratch2().as_ptr(), watchdog.scratch3().as_ptr(), watchdog.scratch4().as_ptr(), watchdog.scratch5().as_ptr(), watchdog.scratch6().as_ptr(), watchdog.scratch7().as_ptr(), watchdog.scratch0().as_ptr(), ]; for (register, word) in registers.into_iter().zip(then.words()) { unsafe { register.write_volatile(word) }; } chip.PSM.wdsel().write(|w| unsafe { w.bits(0x01ff_ffff); w.rosc().clear_bit(); w.xosc().clear_bit() }); loop { watchdog.ctrl().modify(|_, w| w.trigger().set_bit()); } }";
        assert_eq!(main, whole);
        assert_eq!(main.matches("unsafe").count(), 4);
        assert_eq!(main.matches("as_ptr").count(), 7);
        assert_eq!(
            main.matches("FILLED.0").count(),
            3,
            "taken once, named to fill and to count"
        );

        let theirs = "    RAM : ORIGIN = 0x20010000, LENGTH = 448K\n";
        let script = fs::read_to_string(root().join("pico/line-adapter/rp235x_riscv.x")).unwrap();
        assert_eq!(script.matches(theirs).count(), 1);
        let build = code_of("pico/memory-trial/build.rs");
        for once in [
            "const THEIRS: &str = \"    RAM : ORIGIN = 0x20010000, LENGTH = 448K\\n\";",
            "const OURS: &str = \"    RAM : ORIGIN = 0x20010000, LENGTH = 4K\\n\";",
            "let script = \"../line-adapter/rp235x_riscv.x\";",
            "assert_eq!(text.matches(THEIRS).count(), 1, \"the script has that line\");",
            "let ours = text.replace(THEIRS, OURS);",
            "fs::write(out.join(\"rp235x_riscv.x\"), ours).expect(\"the script is written\");",
        ] {
            assert_eq!(build.matches(once).count(), 1, "{once}");
        }
        // 64 kB for the program, then its 4 kB from 0x2001_0000, then what it fills from
        // 0x2001_1000, to the end of 520 kB at 0x2008_2000.
        let logic = code_of("firmware/memory-trial/src/lib.rs");
        let filled = "pub const FILLED: (u32, u32) = (0x2001_1000, 0x2008_2000);";
        assert_eq!(logic.matches(filled).count(), 1);
        assert!(script.contains("PROVIDE(_stack_start = ORIGIN(RAM) + LENGTH(RAM));\n"));
        // The one script the linker is told of, by its name alone, and one file of that name.
        let config = fs::read_to_string(root().join("pico/.cargo/config.toml")).unwrap();
        let flags =
            "rustflags = [\"-C\", \"link-arg=--nmagic\", \"-C\", \"link-arg=-Trp235x_riscv.x\"]\n";
        assert_eq!(config.matches(flags).count(), 1);
        assert_eq!(config.matches("link-arg").count(), 2);
        assert_eq!(config.matches("rustflags").count(), 1);
    }

    /// The stand-in for the ROM's loader keeps the radio off ([`radio_is_off_first_in`]), and what
    /// it is sent goes into memory that the linker gives to nothing. The stand-in's room is from
    /// the first byte of the chip's memory to where its program begins; what the program keeps
    /// while it runs is above the program, and ends with the first 512 kB. It gives the boot ROM
    /// that room alone to look for a program in, so its own block is not found. Its text is held
    /// whole, so nothing can be put beside what is read here. It has run on no chip. Not seen here:
    /// that the linker finds this script before any other of that name, and what the chip's
    /// library does with the serial port.
    #[test]
    fn the_loader_stand_in_has_no_radio_in_it() {
        depend_on_these_alone([
            (
                "pico/loader-stand-in",
                vec!["embedded-hal", "rp235x-hal", "tentzhen-loader"],
            ),
            ("firmware/loader", vec![]),
        ]);
        for dir in ["pico/loader-stand-in", "firmware/loader"] {
            assert_eq!(
                dependencies_of(dir, "dev-dependencies"),
                Vec::<String>::new(),
                "{dir}"
            );
        }
        let main = radio_is_off_first_in(
            "pico/loader-stand-in/src/main.rs",
            ("fn main() -> !", 3),
            "_radio",
            &["firmware/loader/src/lib.rs", "firmware/loader/src/rom.rs"],
        );
        let whole = " #![no_std] #![no_main]  use embedded_hal::digital::PinState; use rp235x_hal as hal; use tentzhen_loader::rom::{ROOM, Rom, START, Then}; use tentzhen_loader::{BAUD, FIRST};  use hal::Clock; use hal::fugit::RateExtU32; use hal::gpio::{FunctionUart, Pin, PullNone, PullUp}; use hal::uart::{DataBits, StopBits, UartConfig, UartPeripheral}; use hal::watchdog::ScratchRegister;  #[unsafe(link_section = \".start_block\")] #[used] static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();  const CRYSTAL: u32 = 12_000_000;  #[panic_handler] fn panic(_: &core::panic::PanicInfo) -> ! { loop { core::hint::spin_loop(); } }  #[hal::entry] fn main() -> ! { let mut chip = hal::pac::Peripherals::take().unwrap(); let sio = hal::Sio::new(chip.SIO); let pins = hal::gpio::Pins::new( chip.IO_BANK0, chip.PADS_BANK0, sio.gpio_bank0, &mut chip.RESETS, ); let _radio = pins.gpio23.into_push_pull_output_in_state(PinState::Low);  let mut watchdog = hal::Watchdog::new(chip.WATCHDOG); let clocks = hal::clocks::init_clocks_and_plls( CRYSTAL, chip.XOSC, chip.CLOCKS, chip.PLL_SYS, chip.PLL_USB, &mut chip.RESETS, &mut watchdog, ) .ok() .unwrap();  let tx: Pin<_, FunctionUart, PullNone> = pins.gpio4.reconfigure(); let rx: Pin<_, FunctionUart, PullUp> = pins.gpio5.reconfigure(); let wires = hal::uart::Pins::default().tx(tx).rx(rx); let format = UartConfig::new(BAUD.Hz(), DataBits::Eight, None, StopBits::One); let line = UartPeripheral::new(chip.UART1, wires, &mut chip.RESETS) .enable(format, clocks.peripheral_clock.freq()) .ok() .unwrap();  let memory = unsafe { core::slice::from_raw_parts_mut(FIRST as *mut u8, ROOM) }; loop { let (mut rom, ready) = Rom::begin(memory); line.write_full_blocking(&ready); let then = loop { let mut byte = [0]; if !matches!(line.read_raw(&mut byte), Ok(1)) { continue; } let (says, then) = rom.hear(byte[0], memory); line.write_full_blocking(says.bytes()); if then != Then::Listen { break then; } }; while line.uart_is_busy() {} if then == Then::Start { break; } }  let registers = [ ScratchRegister::Scratch2, ScratchRegister::Scratch3, ScratchRegister::Scratch4, ScratchRegister::Scratch5, ScratchRegister::Scratch6, ScratchRegister::Scratch7, ]; for (register, word) in registers.into_iter().zip(START) { watchdog.write_scratch(register, word); } chip.PSM.wdsel().write(|w| unsafe { w.bits(0x01ff_ffff); w.rosc().clear_bit(); w.xosc().clear_bit() }); let watchdog = unsafe { hal::pac::WATCHDOG::steal() }; loop { watchdog.ctrl().modify(|_, w| w.trigger().set_bit()); } }";
        assert_eq!(main, whole);
        assert_eq!(main.to_lowercase().matches("radio").count(), 1);
        // The pins' type and the kinds of pin, the chip's half of them, the radio's switch, and
        // the line's two.
        assert_eq!(main.to_lowercase().matches("gpio").count(), 6);
        // The attribute that places what the boot ROM reads, the memory for what is taken in, the
        // register that says what a start by the watchdog starts again, and the watchdog taken a
        // second time to make that start.
        assert_eq!(main.matches("unsafe").count(), 4);
        assert_eq!(main.matches("from_raw_parts").count(), 1);
        assert_eq!(
            main.matches("memory").count(),
            3,
            "made, emptied and written to"
        );
        assert_eq!(
            main.matches("START").count(),
            2,
            "named, and written to the watchdog"
        );

        // The room, then 32 kB of program, then 32 kB for what it keeps, to the end of 512 kB.
        let (first, room, kb) = (0x2000_0000_u32, 0x7_0000_u32, 1024_u32);
        assert_eq!(first + room, 0x2007_0000);
        assert_eq!(first + room + 32 * kb, 0x2007_8000);
        assert_eq!(first + room + 64 * kb, first + 512 * kb);
        let logic = code_of("firmware/loader/src/lib.rs");
        assert_eq!(
            logic.matches("pub const FIRST: u32 = 0x2000_0000;").count(),
            1
        );
        let rom = code_of("firmware/loader/src/rom.rs");
        assert_eq!(rom.matches("pub const ROOM: usize = 0x7_0000;").count(), 1);
        let start = "pub const START: [u32; 6] = [ FIRST, ROOM as u32, MAGIC, MAGIC ^ \
                     MAGIC.wrapping_neg(), 3, MAGIC, ];";
        assert_eq!(rom.matches(start).count(), 1);
        let script = fs::read_to_string(root().join("pico/line-adapter/rp235x_riscv.x")).unwrap();
        let build = code_of("pico/loader-stand-in/build.rs");
        let theirs = [
            "    FLASH : ORIGIN = 0x20000000, LENGTH = 64K\n",
            "    RAM : ORIGIN = 0x20010000, LENGTH = 448K\n",
        ];
        for line in theirs {
            assert_eq!(script.matches(line).count(), 1, "{line}");
        }
        for once in [
            "const THEIRS: [&str; 2] = [ \"    FLASH : ORIGIN = 0x20000000, LENGTH = 64K\\n\", \
             \"    RAM : ORIGIN = 0x20010000, LENGTH = 448K\\n\", ];",
            "const OURS: [&str; 2] = [ \"    FLASH : ORIGIN = 0x20070000, LENGTH = 32K\\n\", \
             \"    RAM : ORIGIN = 0x20078000, LENGTH = 32K\\n\", ];",
            "let script = \"../line-adapter/rp235x_riscv.x\";",
            "for (theirs, ours) in THEIRS.into_iter().zip(OURS) {",
            "assert_eq!(text.matches(theirs).count(), 1, \"the script has that line\");",
            "text = text.replace(theirs, ours);",
            "fs::write(out.join(\"rp235x_riscv.x\"), text).expect(\"the script is written\");",
        ] {
            assert_eq!(build.matches(once).count(), 1, "{once}");
        }
        assert!(script.contains("PROVIDE(_stack_start = ORIGIN(RAM) + LENGTH(RAM));\n"));
    }

    /// The pulse meter keeps the radio off ([`radio_is_off_first_in`]), and drives no other pin:
    /// the one it reads is pulled high and given to one of the chip's pulse blocks, which was
    /// set to count that pin's rises before, and the pin's own switch is set never to drive
    /// straight after, before the count begins. Its ports are the line adapter's, and its
    /// linker's script is the adapter's, unchanged. Its unsafe code is the attribute that places
    /// what the boot ROM reads. Its text is held whole, so nothing can be put beside what is
    /// read here. Not seen here: what the chip's library does with a pin by itself, what the
    /// chip's block does with its pin, which the chip's datasheet says, nor that it enables no
    /// interrupt.
    #[test]
    fn the_pulse_meter_has_no_radio_in_it() {
        depend_on_these_alone([
            (
                "pico/pulse-meter",
                vec![
                    "embedded-hal",
                    "rp235x-hal",
                    "tentzhen-line-adapter",
                    "tentzhen-pulse-meter",
                    "usb-device",
                ],
            ),
            ("firmware/pulse-meter", vec![]),
        ]);
        for dir in ["pico/pulse-meter", "firmware/pulse-meter"] {
            assert_eq!(
                dependencies_of(dir, "dev-dependencies"),
                Vec::<String>::new(),
                "{dir}"
            );
        }
        let main = radio_is_off_first_in(
            "pico/pulse-meter/src/main.rs",
            ("fn main() -> !", 3),
            "_radio",
            &[
                "firmware/pulse-meter/src/lib.rs",
                "firmware/line-adapter/src/lib.rs",
                "firmware/line-adapter/src/ports.rs",
            ],
        );
        let whole = " #![no_std] #![no_main]  use embedded_hal::digital::{InputPin, PinState}; use rp235x_hal as hal; use tentzhen_line_adapter::{PIECE, Usb, ports::Ports}; use tentzhen_pulse_meter::{Chip, Meter, Port};  use hal::gpio::bank0::Gpio5; use hal::gpio::{FunctionPwm, OutputEnableOverride, Pin, PullUp}; use hal::pwm::{CountRisingEdge, Pwm2, Slice, Slices}; use usb_device::bus::UsbBusAllocator;  #[unsafe(link_section = \".start_block\")] #[used] static IMAGE: hal::block::ImageDef = hal::block::ImageDef::secure_exe();  const CRYSTAL: u32 = 12_000_000;  #[panic_handler] fn panic(_: &core::panic::PanicInfo) -> ! { loop { core::hint::spin_loop(); } }  struct Watched { timer: hal::Timer<hal::timer::CopyableTimer0>, pin: Pin<Gpio5, FunctionPwm, PullUp>, counter: Slice<Pwm2, CountRisingEdge>, }  impl Chip for Watched { fn now(&mut self) -> u32 { self.timer.get_counter_low() }  fn high(&mut self) -> bool { self.pin.as_input().is_high().unwrap_or(false) }  fn rises(&mut self) -> u16 { self.counter.get_counter() } }  struct To<'a, U: Usb>(&'a mut U);  impl<U: Usb> Port for To<'_, U> { fn open(&self) -> bool { self.0.open() }  fn asked(&mut self) -> bool { self.0.take(&mut [0; PIECE]) > 0 }  fn give(&mut self, bytes: &[u8]) -> usize { self.0.give(bytes) } }  #[hal::entry] fn main() -> ! { let mut chip = hal::pac::Peripherals::take().unwrap(); let sio = hal::Sio::new(chip.SIO); let pins = hal::gpio::Pins::new( chip.IO_BANK0, chip.PADS_BANK0, sio.gpio_bank0, &mut chip.RESETS, ); let _radio = pins.gpio23.into_push_pull_output_in_state(PinState::Low);  let mut watchdog = hal::Watchdog::new(chip.WATCHDOG); let clocks = hal::clocks::init_clocks_and_plls( CRYSTAL, chip.XOSC, chip.CLOCKS, chip.PLL_SYS, chip.PLL_USB, &mut chip.RESETS, &mut watchdog, ) .ok() .unwrap(); let mut counter = Slices::new(chip.PWM, &mut chip.RESETS) .pwm2 .into_mode::<CountRisingEdge>(); counter.set_div_int(1); counter.set_div_frac(0); counter.set_top(u16::MAX); let mut pin = counter.input_from(pins.gpio5.into_pull_type::<PullUp>()); pin.set_output_enable_override(OutputEnableOverride::Disable); counter.enable(); let mut watched = Watched { timer: hal::Timer::new_timer0(chip.TIMER0, &mut chip.RESETS, &clocks), pin, counter, };  let bus = UsbBusAllocator::new(hal::usb::UsbBus::new( chip.USB, chip.USB_DPRAM, clocks.usb_clock, true, &mut chip.RESETS, )); let mut ports = Ports::named(&bus, \"Tentzhen pulse meter\").ok().unwrap();  let mut meter = Meter::default(); loop { ports.poll(); meter.turn(&mut watched, &mut To(&mut ports.line)); } }";
        assert_eq!(main, whole);
        assert_eq!(main.to_lowercase().matches("radio").count(), 1);
        // Where the pin's type is from, twice over, and where it is kept; the kinds of pin; the
        // pins' type; the chip's half of them; the radio's switch; and the pin that is read.
        assert_eq!(main.to_lowercase().matches("gpio").count(), 8);
        // One pin is made to drive, the radio's. The pulse block is set to count rises, and
        // the pin that is read is pulled high.
        assert_eq!(main.matches("into_").count(), 3);
        // In this order: the block is set to count its pin's rises, by ones and all the way
        // round; it is given its one pin, pulled high; that pin's own switch is set never to
        // drive, which giving it to the block had set back; and the count begins.
        let counts = "let mut counter = Slices::new(chip.PWM, &mut chip.RESETS) .pwm2 \
                      .into_mode::<CountRisingEdge>(); counter.set_div_int(1); \
                      counter.set_div_frac(0); counter.set_top(u16::MAX); let mut pin = \
                      counter.input_from(pins.gpio5.into_pull_type::<PullUp>()); \
                      pin.set_output_enable_override(OutputEnableOverride::Disable); \
                      counter.enable();";
        for once in [
            counts,
            "pin: Pin<Gpio5, FunctionPwm, PullUp>, counter: Slice<Pwm2, CountRisingEdge>, }",
            "fn high(&mut self) -> bool { self.pin.as_input().is_high().unwrap_or(false) }",
            "fn rises(&mut self) -> u16 { self.counter.get_counter() }",
        ] {
            assert_eq!(main.matches(once).count(), 1, "{once}");
        }
        for (name, times) in [
            // The radio's switch is the one output. The other three are the setting that keeps
            // the read pin from driving: where it is from, what sets it, and what it is set to.
            ("output", 4),
            // Those three, and what begins the count.
            ("enable", 4),
            // The pulse block: the kind of pin that is its own, where that is from and in the
            // read pin's type; where its types are from, twice over; in the count's type; and
            // where it is taken from the chip, twice over.
            ("pwm", 7),
            ("set_high", 0),
            ("set_low", 0),
            ("toggle", 0),
            ("uart", 0),
            ("steal", 0),
            ("interrupt", 0),
            ("irq", 0),
            ("output_to", 0),
            ("channel", 0),
            ("duty", 0),
        ] {
            let found = main.to_lowercase().matches(name).count();
            assert_eq!(found, times, "{name}");
        }
        assert_eq!(main.matches("unsafe").count(), 1);
        assert_eq!(
            code_of("pico/pulse-meter/build.rs"),
            code_of("pico/controller-trial/build.rs")
        );
        let build = code_of("pico/pulse-meter/build.rs");
        for once in [
            "let script = \"../line-adapter/rp235x_riscv.x\";",
            "fs::copy(script, out.join(\"rp235x_riscv.x\")).expect(\"the script is copied\");",
        ] {
            assert_eq!(build.matches(once).count(), 1, "{once}");
        }
    }

    /// The brain's panel, guard and apps are for partitions on seL4, and speak to a machine in the
    /// dock's words, so their crate depends on those, on the pages the parts leave things in for
    /// each other, and on the massage table's own crates: its parts by name, the guard's rules, its
    /// app, and the pretend table that stands in for a machine. The trusted parts name neither the
    /// app's crate nor the pretend table's. Its tests run the guard's cable through the serial
    /// port's own driver, which depends on nothing (`riscv-computer/ns16550`).
    #[test]
    fn the_menu_depends_on_the_dock_s_words_and_the_table_s_crates_alone() {
        assert_eq!(
            dependencies_of("firmware/menu", "dependencies"),
            [
                "tentzhen-dock",
                "tentzhen-massage",
                "tentzhen-massage-parts",
                "tentzhen-masseur",
                "tentzhen-ninep",
                "tentzhen-pages",
                "tentzhen-touch"
            ]
        );
        for part in [
            "cable", "care", "guard", "kinds", "panel", "parts", "screen",
        ] {
            let path = format!("firmware/menu/src/{part}.rs");
            let code = fs::read_to_string(root().join(&path)).unwrap();
            for of in ["tentzhen_masseur", "tentzhen_massage::"] {
                assert!(!code.contains(of), "{path} names {of}");
            }
        }
        for (kind, on) in [
            ("build-dependencies", vec![]),
            ("dev-dependencies", vec!["tentzhen-ns16550"]),
        ] {
            assert_eq!(dependencies_of("firmware/menu", kind), on, "{kind}");
        }
        for kind in ["dependencies", "build-dependencies", "dev-dependencies"] {
            let of = dependencies_of("riscv-computer/ns16550", kind);
            assert_eq!(of, Vec::<String>::new(), "{kind}");
        }
    }

    /// The pretend massage table takes the dock's words, and its parts by name, and nothing else.
    /// Above all it takes nothing from the brain: its judge is what the brain's rules are held to,
    /// so it can know none of them (docs/massage-table.md). The rules take nothing of the table's
    /// but the parts by name, and of the brain's but how a page is written, for what an app may
    /// read of the person. They meet the table and its judge only in their tests. So does the
    /// massage app, which reads the rules' map and account besides.
    #[test]
    fn the_massage_table_and_its_judge_know_nothing_of_the_brain() {
        assert_eq!(
            dependencies_of("firmware/massage-parts", "dependencies"),
            ["tentzhen-dock"]
        );
        let table = ["tentzhen-dock", "tentzhen-massage-parts"];
        let rules = ["tentzhen-dock", "tentzhen-massage-parts", "tentzhen-pages"];
        for (of, on) in [
            ("firmware/massage", &table[..]),
            ("firmware/touch", &rules[..]),
        ] {
            assert_eq!(dependencies_of(of, "dependencies"), on, "{of}");
            assert!(dependencies_of(of, "build-dependencies").is_empty());
        }
        assert_eq!(
            dependencies_of("firmware/pages", "dependencies"),
            ["tentzhen-dock", "tentzhen-ninep"]
        );
        for kind in ["build-dependencies", "dev-dependencies"] {
            for of in ["firmware/massage", "firmware/massage-parts"] {
                assert!(dependencies_of(of, kind).is_empty(), "{of} {kind}");
            }
        }
        for of in ["firmware/touch", "firmware/masseur"] {
            assert_eq!(
                dependencies_of(of, "dev-dependencies"),
                ["tentzhen-massage"],
                "{of}"
            );
        }
        assert_eq!(
            dependencies_of("firmware/masseur", "dependencies"),
            ["tentzhen-dock", "tentzhen-massage-parts", "tentzhen-touch"]
        );
        let judge = fs::read_to_string(root().join("firmware/massage/src/judge.rs")).unwrap();
        assert!(!judge.contains("tentzhen_dock"), "nor of the dock");
    }

    /// The Quality Gate runs every check of the dock's crate: its build for both ends' chips,
    /// Verus over it, by the Verus the step before installs, and Kani, with a summary of satisfied
    /// covers for each harness. The crate has none of what [`unproved`] lists, and what the proof
    /// is read for, the proved function with its contract, the one call of it, the theorem and its
    /// two corollaries, is in it word for word, each in the file it is counted in. Every file of
    /// it but its tests is in the trusted base, as code nothing proves, as the layout, or as the
    /// proof. docs/machine-dock.md gives Verus's last line, and how to run it, as the gate has it.
    #[test]
    fn the_gate_runs_every_check_of_the_dock_s_words() {
        let folder = "firmware/dock/src";
        let mut names: Vec<String> = fs::read_dir(root().join(folder))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "brain.rs",
                "layout.rs",
                "lemmas.rs",
                "lib.rs",
                "line.rs",
                "machine.rs",
                "reader.rs",
                "spec.rs",
                "tests.rs"
            ]
        );
        let text = |name: &str| fs::read_to_string(root().join(folder).join(name)).unwrap();
        let source: String = names.iter().map(|name| text(name)).collect();
        assert_eq!(unproved(&source), None);
        let marked = |mark: &str| {
            let lines = source.lines().filter(|l| l.trim().starts_with(mark));
            lines.count()
        };
        assert_eq!(marked("#[ignore"), 0);
        let harnesses = marked("#[kani::proof");
        assert!(harnesses >= 12);
        for (name, held) in [
            (
                "lib.rs",
                "    /// no contract itself.
    pub fn read(frame: &[u8]) -> Result<Self, Refused> {
        read(frame)
    }
",
            ),
            (
                "reader.rs",
                "#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_read(frame@) {
            Ok(message) => r is Ok && message_view(r->Ok_0) == message,
            Err(e) => r is Err && r->Err_0 == e,
        },
))]
pub(crate) fn read(frame: &[u8]) -> Result<Message, Refused> {
    let mut r = Reader(checked(frame)?);
    let code = r.u8()?;
    let message = fields(code, &mut r)?;
    r.end()?;
    Ok(message)
}
",
            ),
            (
                "layout.rs",
                "pub proof fn a_frame_is_read_as_the_message_it_is(f: Seq<u8>, m: MessageV)
    ensures
        s_read(f) == Ok::<MessageV, Refused>(m) <==> (wf(m) && f == frame(m)),
{
",
            ),
            (
                "layout.rs",
                "pub proof fn a_frame_is_one_message_s(m: MessageV, other: MessageV)
    requires
        wf(m),
        wf(other),
        frame(m) == frame(other),
    ensures
        m == other,
{
",
            ),
            (
                "layout.rs",
                "pub proof fn a_frame_fits_the_line(m: MessageV)
    requires
        wf(m),
    ensures
        frame(m).len() <= 922 <= FRAME,
{
",
            ),
        ] {
            assert_eq!(
                text(name).matches(held).count(),
                1,
                "{name} has once:\n{held}"
            );
            assert_eq!(source.matches(held).count(), 1);
        }
        kept_apart(&Proof {
            id: "dock-reader",
            claim: "dock-proved",
            layout: "dock-layout",
            folder,
            defines: &[
                "\npub enum MessageV {\n",
                "\npub open(crate) spec fn things_view(",
                "\npub open(crate) spec fn aims_view(",
                "\npub open(crate) spec fn readings_view(",
                "\npub open spec fn message_view(",
                "\npub open spec fn wf(",
                "\npub open spec fn check_of(",
                "\npub open spec fn frame(",
            ],
            states: &["s_read"],
        });
        let base = manifest(&root().join("trusted-base.toml"));
        let entries = base["entry"].as_array().unwrap();
        let rules = entries
            .iter()
            .find(|e| e["id"].as_str() == Some("dock-rules"))
            .unwrap();
        let files: Vec<&str> = rules["code"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f.as_str().unwrap())
            .collect();
        let of = |name: &str| format!("{folder}/{name}");
        assert_eq!(
            files,
            ["lib.rs", "line.rs", "machine.rs", "brain.rs"].map(of),
            "with the layout, the reader and its proof, every file but the tests"
        );

        let gate = fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        let built = "        run: |
          cargo build -p tentzhen-dock --target thumbv8m.main-none-eabi --locked
          cargo build -p tentzhen-dock --target riscv64imac-unknown-none-elf --locked
";
        let kani = format!(
            "        run: |
          set -o pipefail
          cargo kani -p tentzhen-dock | tee \"$RUNNER_TEMP/kani-dock.txt\"
          awk '/cover properties satisfied/ {{ n++; if ($2 != $4) bad = 1 }}
               END {{ if (bad || n != {harnesses}) exit 1 }}' \"$RUNNER_TEMP/kani-dock.txt\"
"
        );
        let before = "          grep -qx 'verification results:: ";
        let after = " verified, 0 errors' \"$RUNNER_TEMP/verus-dock.txt\"\n";
        let (rest, _) = gate
            .split_once(after)
            .expect("the gate holds Verus's count");
        let (_, count) = rest.rsplit_once(before).unwrap();
        assert!(count.parse::<u32>().is_ok_and(|n| n > 0), "{count:?}");
        let crate_manifest = fs::read_to_string(root().join("firmware/dock/Cargo.toml")).unwrap();
        assert!(crate_manifest.contains("\nedition.workspace = true\n"));
        let workspace = manifest(&root().join("Cargo.toml"));
        let edition = workspace["workspace"]["package"]["edition"]
            .as_str()
            .unwrap();
        let run = format!("--crate-type=lib --edition={edition} {folder}/lib.rs");
        let verus = format!(
            "        run: |
          set -o pipefail
          \"$RUNNER_TEMP/verus/verus-x86-linux/verus\" {run} 2>&1 | tee \"$RUNNER_TEMP/verus-dock.txt\"
{before}{count}{after}"
        );
        for step in [built, &kani, &verus] {
            assert!(gate.contains(step), "the gate lacks:\n{step}");
        }
        let installed = gate
            .find("unzip -q \"$f\" -d \"$RUNNER_TEMP/verus\"")
            .unwrap();
        assert!(
            installed < gate.find(&verus).unwrap(),
            "Verus is there by then"
        );
        let doc = fs::read_to_string(root().join("docs/machine-dock.md")).unwrap();
        let last = format!("\"{count} verified, 0 errors\"");
        assert_eq!(doc.matches(&last).count(), 1, "the doc gives {last}, once");
        assert_eq!(doc.matches(" verified, 0 errors").count(), 1);
        assert!(doc.contains(&format!("verus {run}")), "and how to run it");
    }

    /// The fab verifier's judge goes into the verifier's firmware on the Pico 2, so at run time it
    /// reads TPM structures, checks P-256 signatures and hashes with SHA-256, and nothing more.
    #[test]
    fn the_verifier_depends_only_on_what_its_checks_need() {
        assert_eq!(
            runtime_dependencies("firmware/verifier"),
            ["p256", "sha2", "tpm2-protocol"]
        );
    }

    /// Every workflow in .github/workflows, by file name, with its text.
    fn workflows() -> Vec<(String, String)> {
        let mut out: Vec<(String, String)> = fs::read_dir(root().join(".github/workflows"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.extension().is_some_and(|x| x == "yml"))
            .map(|p| {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                (name, fs::read_to_string(&p).unwrap())
            })
            .collect();
        out.sort();
        out
    }

    /// Every action a workflow uses is pinned to a commit, with the release it is in a comment
    /// (CLAUDE.md: "Pin every dependency version"): a tag can be moved, a commit cannot.
    #[test]
    fn every_action_is_pinned_by_commit() {
        let mut actions = 0;
        for (file, text) in workflows() {
            for line in text.lines() {
                let Some((_, used)) = line.split_once("uses: ") else {
                    continue;
                };
                actions += 1;
                let (action, rest) = used.split_once('@').unwrap_or((used, ""));
                let (sha, release) = rest.split_once(" # ").unwrap_or((rest, ""));
                let pinned = sha.len() == 40
                    && sha
                        .chars()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
                    && release.starts_with('v');
                assert!(pinned, "{file}: {action} is not pinned by commit: {line:?}");
            }
        }
        assert!(actions >= 7, "found {actions} actions");
    }

    /// A newer push to a pull request cancels the Quality Gate's older run on it; a run on main, or
    /// one started by hand, is a concurrency group of its own, so nothing cancels it or holds it
    /// back. Text only: that GitHub does so is seen on a pull request, not here.
    #[test]
    fn a_newer_push_cancels_only_a_pull_request_s_older_gate_run() {
        let (_, gate) = workflows()
            .into_iter()
            .find(|(f, _)| f == "quality-gate.yml")
            .unwrap();
        for needed in [
            "\nconcurrency:\n",
            "  group: quality-gate-${{ github.event.pull_request.number || github.run_id }}\n",
            "  cancel-in-progress: ${{ github.event_name == 'pull_request' }}\n",
        ] {
            assert!(gate.contains(needed), "the Quality Gate lacks {needed:?}");
        }
        assert_eq!(
            gate.matches("concurrency:").count(),
            1,
            "one concurrency block"
        );
        assert!(
            !gate.lines().any(|l| l.trim_start().starts_with("queue:")),
            "a queue would hold main's runs together"
        );
    }

    /// The Pages workflow's guard, as the `if:` of the job that uploads `site/`.
    const GUARD: &str = concat!(
        "    if: >-\n",
        "      (github.event_name == 'workflow_run'\n",
        "        && github.event.workflow_run.conclusion == 'success'\n",
        "        && github.event.workflow_run.event == 'push'\n",
        "        && github.event.workflow_run.head_branch == 'main'\n",
        "        && github.event.workflow_run.head_repository.full_name == github.repository\n",
        "        && github.event.workflow_run.head_sha == github.sha)\n",
        "      || (github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/main')\n",
    );

    /// tentzhen.com is published from main only, after main's Quality Gate passed on that commit,
    /// and only while that commit is still main's head: in a workflow_run, `github.sha` is the
    /// "Last commit on default branch" (github/docs at bd60abd2de,
    /// content/actions/reference/workflows-and-actions/events-that-trigger-workflows.md), so an
    /// older commit's slower gate run doesn't publish over a newer one's.
    /// `branches: [main]` matches a branch's name alone, which a pull request from a fork can
    /// share, so the job that uploads `site/` is guarded, and its `if:` is [`GUARD`] exactly: a
    /// condition dropped, `|| true` added, or the `if:` turned into a comment fails here. The
    /// deploy is a job of its own (in the upload's own job, deploy-pages found no artifact:
    /// actions/deploy-pages#451, and the comment in pages.yml). It needs the upload's job and has
    /// no `if:` of its own, so a guard that skips the upload skips it: "If a job fails or is
    /// skipped, all jobs that need it are skipped unless the jobs use a conditional expression that
    /// causes the job to continue" (github/docs at daeca22ac0,
    /// data/reusables/actions/jobs/section-using-jobs-in-a-workflow-needs.md).
    #[test]
    fn the_pages_workflow_publishes_only_a_commit_main_s_gate_passed() {
        let (_, gate) = workflows()
            .into_iter()
            .find(|(f, _)| f == "quality-gate.yml")
            .unwrap();
        assert!(gate.contains("\nname: Quality Gate\n"));
        let (_, pages) = workflows()
            .into_iter()
            .find(|(f, _)| f == "pages.yml")
            .unwrap();
        for needed in ["workflows: [Quality Gate]", "path: site\n"] {
            assert!(pages.contains(needed), "pages.yml lacks {needed:?}");
        }
        let jobs = jobs(&pages);
        let using = |action: &str| -> Vec<&(String, String)> {
            let step = format!("uses: actions/{action}@");
            jobs.iter()
                .filter(|(_, text)| text.contains(&step))
                .collect()
        };
        let (upload, deploy) = (using("upload-pages-artifact"), using("deploy-pages"));
        assert_eq!(upload.len(), 1, "one job uploads site/");
        assert_eq!(deploy.len(), 1, "one job deploys it");
        let ((upload, guarded), (_, deploy)) = (upload[0], deploy[0]);
        assert!(
            !deploy.contains("uses: actions/upload-pages-artifact@"),
            "the deploy is a job of its own, not the upload's"
        );
        // The job's own `if:`, at the job's key indent, and the lines indented under it.
        let lines: Vec<&str> = guarded.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.starts_with("    if:"))
            .unwrap_or_else(|| panic!("the upload's job, {upload}, has no if:"));
        let end = lines[at + 1..]
            .iter()
            .position(|l| !l.starts_with("      "))
            .map_or(lines.len(), |n| at + 1 + n);
        assert_eq!(
            lines[at..end].join("\n") + "\n",
            GUARD,
            "the upload's job, {upload}, is guarded by GUARD, exactly"
        );
        assert!(
            guarded.contains("ref: ${{ github.event.workflow_run.head_sha || github.sha }}"),
            "the upload's job, {upload}, checks out the commit the gate passed"
        );
        assert!(
            deploy.lines().any(|l| l == format!("    needs: {upload}")),
            "the deploy needs {upload}, so the guard that skips {upload} skips it too"
        );
        assert!(
            !deploy.lines().any(|l| l.trim_start().starts_with("if:")),
            "the deploy has no if: of its own, which could run it when the guard skipped {upload}"
        );
    }

    /// A workflow's jobs, each as its name and the lines under it: from one `  <name>:` line under
    /// `jobs:` to the next.
    fn jobs(workflow: &str) -> Vec<(String, String)> {
        let (_, body) = workflow.split_once("\njobs:\n").expect("a jobs: block");
        let mut out: Vec<(String, String)> = Vec::new();
        for line in body.lines() {
            let name = line
                .strip_prefix("  ")
                .filter(|rest| !rest.starts_with([' ', '#']))
                .and_then(|rest| rest.strip_suffix(':'));
            match (name, out.last_mut()) {
                (Some(name), _) => out.push((name.to_string(), String::new())),
                (None, Some((_, text))) => {
                    text.push_str(line);
                    text.push('\n');
                }
                (None, None) => {}
            }
        }
        out
    }

    /// Every text file is LF in the index and in the checkout the test runs in, so the bytes the
    /// lab log's chain, the Quality Gate's steps and the tests compare are the bytes committed. Git
    /// for Windows turns `core.autocrlf` on in its own config, and without `.gitattributes`'s
    /// `eol=lf` that checks out every line with CRLF. Only the fonts' licenses are kept byte for
    /// byte as committed (`-text`).
    #[test]
    fn every_text_file_checks_out_with_lf() {
        let out = Command::new("git")
            .args(["ls-files", "--eol", "-z"])
            .current_dir(root())
            .output()
            .unwrap();
        assert!(out.status.success(), "git ls-files --eol");
        let listing = String::from_utf8(out.stdout).unwrap();
        let (mut files, mut kept) = (0, 0);
        for entry in listing.split_terminator('\0') {
            // `i/<eol> w/<eol> attr/<attributes>`, a tab, and the path.
            let (eol, path) = entry.split_once('\t').unwrap();
            let mut fields = eol.split_whitespace();
            let (index, tree) = (fields.next().unwrap(), fields.next().unwrap());
            let attr = fields.collect::<Vec<_>>().join(" ");
            files += 1;
            if attr == "attr/-text" {
                kept += 1;
                assert!(
                    path.starts_with("site/fonts/OFL-") && path.ends_with(".txt"),
                    "{path} is kept as it is: only the fonts' licenses are"
                );
                continue;
            }
            assert_eq!(attr, "attr/text=auto eol=lf", "{path}");
            for (side, eol) in [("index", index), ("checkout", tree)] {
                assert!(
                    !eol.ends_with("/crlf") && !eol.ends_with("/mixed"),
                    "{path} has {eol} line endings in the {side}: LF only"
                );
            }
        }
        assert!(
            files >= 100 && kept == 3,
            "found {files} files, {kept} kept"
        );
    }

    /// The Kani harnesses and tests in the workspace, by package name.
    #[derive(Default)]
    struct Code {
        harnesses: BTreeMap<String, BTreeSet<String>>,
        tests: BTreeMap<String, BTreeSet<String>>,
    }

    /// The tests under gateware/: in each `test_*.py`, the cocotb tests, functions marked
    /// `@cocotb.test(...)` through any other decorators between the mark and the `async def`; and
    /// pytest's own, the top-level functions named `test_*`, which run the cocotb tests or check
    /// the Python that builds the gateware. The gateware's tests are cocotb, as CLAUDE.md's
    /// language policy has them, run by pytest, so a referent names one as `gateware <name>`
    /// (docs/littlebit.md, "Grading a training run").
    fn gateware_tests() -> BTreeSet<String> {
        let mut found = BTreeSet::new();
        let mut stack = vec![root().join("gateware")];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                if path.is_dir() {
                    stack.push(path);
                    continue;
                }
                if !(name.starts_with("test_") && name.ends_with(".py")) {
                    continue;
                }
                let mut pending = false;
                for line in fs::read_to_string(&path).unwrap().lines() {
                    if let Some(rest) = line.strip_prefix("def test_") {
                        found.insert(format!("test_{}", rest.split('(').next().unwrap()));
                    }
                    let line = line.trim();
                    if line.starts_with("@cocotb.test(") {
                        pending = true;
                    } else if let (true, Some(rest)) = (pending, line.strip_prefix("async def ")) {
                        found.insert(rest.split('(').next().unwrap().to_string());
                        pending = false;
                    } else if !line.starts_with('@') {
                        pending = false;
                    }
                }
            }
        }
        found
    }

    /// Reads every member's sources for functions marked `#[kani::proof]` or `#[test]`, through
    /// any other attributes between the mark and the `fn`; and the cocotb tests, as `gateware`'s.
    fn code() -> Code {
        let mut code = Code::default();
        for m in members() {
            let package = manifest(&root().join(&m).join("Cargo.toml"))["package"]["name"]
                .as_str()
                .unwrap()
                .to_string();
            let mut stack = vec![root().join(&m).join("src")];
            while let Some(dir) = stack.pop() {
                for entry in fs::read_dir(dir).unwrap() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        stack.push(path);
                        continue;
                    }
                    if path.extension().is_none_or(|x| x != "rs") {
                        continue;
                    }
                    let mut pending: Option<bool> = None;
                    for line in fs::read_to_string(&path).unwrap().lines() {
                        let line = line.trim();
                        if line.starts_with("#[kani::proof") {
                            pending = Some(true);
                        } else if line == "#[test]" {
                            pending = Some(false);
                        } else if let (Some(kani), Some(rest)) = (pending, line.strip_prefix("fn "))
                        {
                            let name = rest.split(['(', '<']).next().unwrap().to_string();
                            let set = if kani {
                                &mut code.harnesses
                            } else {
                                &mut code.tests
                            };
                            set.entry(package.clone()).or_default().insert(name);
                            pending = None;
                        } else if !line.starts_with("#[") {
                            pending = None;
                        }
                    }
                }
            }
        }
        code.tests.insert("gateware".into(), gateware_tests());
        code
    }

    /// The Kani version the Quality Gate installs.
    fn kani_version() -> String {
        let workflow =
            fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        let (_, rest) = workflow
            .split_once("kani-verifier --version ")
            .expect("the Quality Gate installs Kani");
        rest.split_whitespace().next().unwrap().to_string()
    }

    /// The Verus release the Quality Gate installs.
    fn verus_version() -> String {
        let workflow =
            fs::read_to_string(root().join(".github/workflows/quality-gate.yml")).unwrap();
        let (_, rest) = workflow
            .split_once("\n          VERUS: ")
            .expect("the Quality Gate installs Verus");
        rest.lines().next().unwrap().trim().to_string()
    }

    /// What is wrong with a claim's referent of `kind` (`check`, `test` or `proof`), if anything.
    /// A check is `<package> <harness>; Kani <version>; <bound>`, naming a harness in that package
    /// and the version the Quality Gate runs. A test is `<package> <test>`. A proof is
    /// `<path>; <tool> <version>`, naming a file in the repo, and a proof by Verus the release
    /// the Quality Gate runs.
    fn referent_problem(kind: &str, referent: &str, code: &Code, kani: &str) -> Option<String> {
        let fields: Vec<&str> = referent.split("; ").collect();
        let named = |set: &BTreeMap<String, BTreeSet<String>>| match fields[0].split_once(' ') {
            Some((package, name)) if set.get(package).is_some_and(|s| s.contains(name)) => None,
            _ => Some(format!("{kind} {referent:?} names no {kind} that exists")),
        };
        match kind {
            "check" => {
                if fields.len() != 3 || fields[2].trim().is_empty() {
                    return Some(format!(
                        "check {referent:?} is not `<package> <harness>; Kani <version>; <bound>`"
                    ));
                }
                if fields[1] != format!("Kani {kani}") {
                    return Some(format!(
                        "check {referent:?} names {}, but the Quality Gate runs Kani {kani}",
                        fields[1]
                    ));
                }
                named(&code.harnesses)
            }
            "test" => named(&code.tests),
            "proof" => match fields.as_slice() {
                [path, tool] if !tool.is_empty() && root().join(path).is_file() => {
                    let verus = verus_version();
                    match tool.strip_prefix("Verus") {
                        Some(version) if version != format!(" {verus}") => Some(format!(
                            "proof {referent:?} names {tool}, but the Quality Gate runs Verus \
                             {verus}"
                        )),
                        _ => None,
                    }
                }
                _ => Some(format!(
                    "proof {referent:?} is not `<path>; <tool> <version>` naming a file"
                )),
            },
            _ => unreachable!(),
        }
    }

    /// Every claim in parts/, builds/, project #7's steps and the dock's stages, as its record and
    /// its table.
    fn claims() -> Vec<(String, Table)> {
        let mut files: Vec<PathBuf> = fs::read_dir(root().join("parts"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        for b in fs::read_dir(root().join("builds")).unwrap() {
            let b = b.unwrap().path();
            if b.is_dir() {
                files.extend(fs::read_dir(b).unwrap().map(|e| e.unwrap().path()));
            }
        }
        files.sort();
        let mut out = Vec::new();
        for f in files
            .iter()
            .filter(|f| f.extension().is_some_and(|x| x == "toml"))
        {
            let at = f.strip_prefix(root()).unwrap().display().to_string();
            for c in manifest(f)
                .get("claim")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                out.push((at.clone(), c.as_table().unwrap().clone()));
            }
        }
        for (file, what) in [("steps.toml", "step"), ("dock.toml", "stage")] {
            let steps = manifest(&root().join("riscv-computer").join(file));
            for s in steps[what].as_array().unwrap() {
                let at = format!("riscv-computer/{file}, {what} {}", s[what]);
                for c in s["claim"].as_array().unwrap() {
                    out.push((at.clone(), c.as_table().unwrap().clone()));
                }
            }
        }
        out
    }

    /// A claim's `check`, `test` or `proof` names code that exists, so no record can take a grade
    /// by naming evidence that is not there (docs/architecture.md, "Rules").
    #[test]
    fn a_code_referent_names_code_that_exists() {
        let (code, kani) = (code(), kani_version());
        let mut checks = 0;
        for (at, claim) in claims() {
            for kind in ["check", "test", "proof"] {
                if let Some(r) = claim.get(kind).and_then(Value::as_str) {
                    checks += usize::from(kind == "check");
                    let problem = referent_problem(kind, r, &code, &kani);
                    assert!(problem.is_none(), "{at}: {}", problem.unwrap());
                }
            }
        }
        assert!(checks >= 5, "found {checks} check referents");
        // Each way a referent can be wrong is refused, and the right one is not.
        let good = format!(
            "tentzhen-enforcer a_refused_input_changes_nothing; Kani {kani}; one input from any state"
        );
        assert_eq!(referent_problem("check", &good, &code, &kani), None);
        for (kind, bad, why) in [
            (
                "check",
                good.replace("a_refused", "an_unwritten"),
                "names no check",
            ),
            (
                "check",
                good.replace(&kani, "0.1.0"),
                "the Quality Gate runs",
            ),
            (
                "check",
                good.replace("tentzhen-enforcer", "tentzhen-lab"),
                "names no check",
            ),
            (
                "check",
                good.replace("; one input from any state", ""),
                "is not",
            ),
            (
                "check",
                good.replace("one input from any state", " "),
                "is not",
            ),
            // A test is not a harness, nor a harness a test.
            (
                "check",
                good.replace(
                    "a_refused_input_changes_nothing",
                    "a_trip_keeps_its_first_cause",
                ),
                "names no check",
            ),
            (
                "test",
                "tentzhen-enforcer a_refused_input_changes_nothing".into(),
                "names no test",
            ),
            (
                "test",
                "tentzhen-enforcer no_such_test".into(),
                "names no test",
            ),
            (
                "test",
                "gateware uart_never_written".into(),
                "names no test",
            ),
            (
                "test",
                "tentzhen-enforcer uart_carries_every_byte_back_to_back".into(),
                "names no test",
            ),
            (
                "proof",
                "gateware/none.sby; SymbiYosys 0.60".into(),
                "naming a file",
            ),
            ("proof", "Cargo.toml".into(), "naming a file"),
            // A proof by Verus names the release the gate runs, whole.
            (
                "proof",
                "firmware/ninep/src/layout.rs; Verus 0.2026.07.12".into(),
                "the Quality Gate runs",
            ),
            (
                "proof",
                format!("firmware/ninep/src/layout.rs; Verus{}", verus_version()),
                "the Quality Gate runs",
            ),
            (
                "proof",
                format!("firmware/ninep/src/none.rs; Verus {}", verus_version()),
                "naming a file",
            ),
        ] {
            let problem = referent_problem(kind, &bad, &code, &kani).unwrap_or_default();
            assert!(problem.contains(why), "{bad}: {problem}");
        }
        assert_eq!(
            referent_problem(
                "test",
                "tentzhen-enforcer a_trip_keeps_its_first_cause",
                &code,
                &kani
            ),
            None
        );
        assert_eq!(
            referent_problem("proof", "Cargo.toml; a tool 1.0", &code, &kani),
            None
        );
        assert_eq!(
            referent_problem(
                "proof",
                &format!("firmware/ninep/src/layout.rs; Verus {}", verus_version()),
                &code,
                &kani
            ),
            None
        );
        // A cocotb test is named as `gateware <name>`.
        assert_eq!(
            referent_problem(
                "test",
                "gateware uart_carries_every_byte_back_to_back",
                &code,
                &kani
            ),
            None
        );
        // So is a pytest test there, and a helper that isn't a test is not one.
        assert_eq!(
            referent_problem(
                "test",
                "gateware test_pll_refuses_what_ecppll_would_not_use",
                &code,
                &kani
            ),
            None
        );
        assert!(!code.tests["gateware"].contains("echoes_every_byte"));
        assert!(!code.tests["gateware"].contains("pll"));
        assert!(
            code.tests["gateware"].len() >= 5,
            "{:?}",
            code.tests["gateware"]
        );
    }
}
