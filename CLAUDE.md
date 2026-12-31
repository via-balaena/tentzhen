# Tentzhen

A site for economical electronics projects that take advantage of the electronics surplus, to
help people survive, and eventually thrive, in the AI economic transition happening now (Jon,
2026-10-08). Project #1 is a bench of open, verifiable instruments built from cheap generic parts;
its instrument #1 is a Red Pitaya-class two-channel digitizer and signal generator. Project #2 is
a LoRa mesh (`docs/mesh.md`). Project #3 is LittleBit × Taalas, a small neural network with its
weights hardwired into the i9, a first step toward a chip that runs SocialJax and Concordia
(`docs/littlebit.md`). Project #4 is an open-source fab, and the town around it, to make those
chips; the town's safety comes first (`docs/fab.md`), and its security is to cover every computer
in its building (`docs/fab-security.md`). Project #5 is a makerspace's stores, with a wired
pick-to-light of our own, growing toward the fab's lot records (`docs/makerspace.md`).
Project #6 is p-bits: a small thermodynamic computer, on the i9 first, checked against
CortenForge's thermostat sims, toward a p-bit chip (`docs/pbits.md`). Project #7 is a
verifiable RISC-V computer: Plan 9's ideas in Rust on seL4's proved kernel, on the VisionFive 2
first (`docs/riscv-computer.md`). Project #8 is OLMo in Rust: Ai2's fully open language model
ported to Rust on Burn, its architecture planned before any code, toward the RISC-V computer and
p-bits (`docs/olmo.md`). Over time Tentzhen is to become "its own simulated shenzhen like
city", this repo "slowly building towards a fully open source planned out city of the future" (Jon,
2026-11-25; `docs/vision.md`). Pronounced "TENT-zhen" (like "tension").

Read before planning anything: `docs/vision.md` (why and for whom), `docs/roadmap.md` (phases and
acceptance criteria), `docs/verification.md` (how every claim is graded), `docs/sourcing.md` (LCSC,
JLCPCB, incoming QA), `docs/scope.md` (instrument #1), `docs/mesh.md` (project #2, the mesh),
`docs/littlebit.md` (project #3, LittleBit × Taalas), `docs/fab.md` (project #4, the open fab and
its town), `docs/fab-security.md` (project #4's security, every computer in its building),
`docs/makerspace.md` (project #5, a makerspace's stores), `docs/pbits.md` (project #6,
p-bits), `docs/riscv-computer.md` (project #7, a verifiable RISC-V computer), `docs/olmo.md`
(project #8, OLMo in Rust),
`docs/architecture.md` (how records, code and checks fit, and the rules each test holds),
`docs/prior-art.md` (what already exists, and who built it). The warehouse is described in
`docs/data-catalogue.md`, which is generated.

## Every claim carries its grade

No statement about this project's behaviour — in docs, commits, code comments or replies — is
made without saying how it is known, and pointing at the thing that shows it:

| grade | meaning | referent |
|---|---|---|
| `proven` | an unbounded proof was accepted (SBY `prove`, Verus) | proof file + tool version |
| `checked` | a bounded check passed (SBY `bmc`, Kani) — true only up to the stated bound | harness + bound |
| `tested` | tests passed in simulation or on the host | test name |
| `measured` | observed on the bench | measurement record id |
| `trusted` | assumed, and an entry in the trusted base, `trusted-base.toml` | the entry's id |
| `unknown` | not established | — |

An explanation with no referent is written as `unknown`, not as "probably because X".
Model-generated code, including yours, is `unknown` until it earns a grade.

## Safety and permission rules

Never do the following without explicit approval from the user in the current session:

- **Place orders or spend money** (LCSC, AliExpress, JLCPCB, anything). Building carts and BOMs is
  fine. The LCSC client must not implement the API's order endpoints.
- **Write irreversible settings:** OTP memory, eFuses, secure-boot keys, flash protection bits on
  any device.
- **Command a power supply or load** beyond the limits in `lab/limits.toml` (create it before any
  power automation). Default ceilings: 3.4 V and 200 mA for Pico/3.3 V circuits (why 3.4 V:
  `lab/limits.toml`, `[pico_3v3]`).
- **Flash firmware to a device** that is not listed as a lab target (`lab/targets.toml`).
- **Expose any service** outside the isolated lab network, or add internet access for instruments.
- **Start a fab or materials step** (`docs/fab.md`) that handles chemicals, heat, high voltage,
  vacuum or pressure. Even with approval, only under that step's written safety plan, and never
  with the gases and chemicals `docs/fab.md` rules out.

Always:

- Mains: the project designs, builds and wires no mains equipment, and writes no instructions for
  mains wiring. Bought mains equipment listed by a recognised testing lab may be used as sold,
  where it is legal to use there, under its step's safety plan; anything wired in is installed
  by a licensed electrician. No agent switches mains power except through an interlock it can't
  override (Jon, 2026-11-24; `docs/fab.md`, rule 3).
- Safety limits are enforced BELOW the layer an AI agent controls — in the Pico enforcer, not
  only in host software — so no agent can talk its way past them.
- Log every hardware action (what, when, parameters, result) to the lab's append-only log,
  `lab/log/`, with `cargo run -p tentzhen -- log append`.

## LCSC, JLCPCB and shop data

LCSC's API terms forbid bulk capture and forbid hosting or providing retrieved material (including
datasheets and images) to any third party (`docs/sourcing.md`, read 2026-09-28). AliExpress's Terms
of Use forbid re-publishing its listings, and forbid compiling them into a database, by robot or by
hand, without its written permission. Amazon's Conditions of Use exclude any collection and use of
its product listings, descriptions or prices, and any data mining or robots (`docs/sourcing.md`,
both read 2026-10-01). So:

- **Never commit LCSC- or JLCPCB-API-derived data** (prices, stock, datasheets, images, specs).
  Commit only identifiers (`C` numbers, MPNs) and data we measured ourselves.
- **Never commit a shop's listing content** (AliExpress, Amazon or any other: screenshots, photos,
  titles, descriptions, prices, reviews). Commit only the item number (on Amazon, the ASIN), the
  store, and data we measured ourselves.
- API keys live in the macOS Keychain or the environment — never in the repo, a file, or a log.
- Each user brings their own key. Caches are local, under the user's data dir, never in the tree.

## Language policy

| Layer | Language / tools |
|---|---|
| Custom gateware cores (capture, trigger, DDS, LittleBit engines) | Amaranth — it has `Assert`/`Assume`/`Cover` for SBY; Migen has none |
| SoC integration | LiteX (Migen), importing the Amaranth cores as Verilog |
| Gateware tests and proofs | cocotb + Verilator; SymbiYosys |
| Soft-core firmware (VexRiscv, `riscv32`) | Rust |
| Pico firmware (bridges, limit enforcement) | Rust on Tock OS; Embassy where Tock doesn't fit the application, with the reason written beside it (Jon, 2026-11-26). A small program for the chip's RISC-V cores, on which neither runs, may use `rp235x-hal` with no operating system, with its reason beside it too (Jon, 2026-12-31) |
| Mesh node firmware (nRF52840) | Rust on Tock OS, a port of UMSH; until it runs, UMSH's own releases |
| The RISC-V computer's partitions (project #7) | Rust on seL4, with rust-sel4 and its pinned nightly compiler; proofs in Verus, bounded checks in Kani. The kernel is seL4's own, in C, used as published, with any board platform of ours kept apart (`docs/riscv-computer.md`) |
| Host software (ingest, SCPI, MCP, CLI, LCSC client, golden models) | Rust (tokio, duckdb) |
| Model training (project #3) | Python, PyTorch |
| SocialJax's game and its trained policy, run on the computer (project #3) | Python, JAX, as SocialJax is written |
| The language model (project #8) | Rust on Burn (Jon, 2026-12-07; `docs/olmo.md`) |
| Analog simulation / PCB | ngspice / KiCad |
| Physics simulation and co-design (stages, structures, fields) | CortenForge's published crates, Rust |
| Build reproducibility | Nix |

Use CortenForge and Rust wherever they can do the job (Jon, 2026-11-25: "I'd like to always use
CortenForge/Rust where possible"). Python only for gateware, cocotb tests, and throwaway
exploration. Anything long-lived gets rewritten in Rust. Three exceptions: `brand/mural.py`, the source of the mural and the daybreak
skyline, which the Quality Gate checks against the committed SVGs; project #3's model training,
in PyTorch (Jon, 2026-11-21; `docs/littlebit.md`); and the code that runs SocialJax's game and
its trained policy, in JAX as SocialJax is written (`models/cleanup/`; Jon, 2026-11-24). Code
that only reads their outputs is not in it.

## Conventions

- One repo for the whole bench. Planned layout in `docs/roadmap.md`, Phase 0.
- Measurements: SI units in data; raw ADC codes stored alongside converted values.
- Every experiment gets a record: hardware revision, gateware hash, firmware hash, toolchain
  versions, setup notes, results. It is `lab/records/<id>.toml`, read by
  `crates/records/src/measurement.rs`.
- KiCad symbols carry an `LCSC Part #` field (the field JLCPCB fabrication plugins read).
- `main` takes changes only through a PR that passes the Quality Gate
  (`.github/workflows/quality-gate.yml`), with signed commits and linear history; the
  `main-protection` ruleset enforces it. Pin every dependency version.
- Schema first: a new data file gets a typed schema and a loader before anything reads it, and a
  rule it states in a comment becomes a check or a test (`docs/architecture.md`, "Rules").
- Docs are written for someone following along on a budget.
- A proposal says what already exists for the piece it builds (`docs/prior-art.md`, and a new
  search, with its date), and uses an existing building block where it is not the point.
- When a bought part or tool is what stops the next stage of closing a gap, engineering and
  making our own, at a fraction of the cost and meeting every safety mark, is raised with Jon
  (Jon, 2026-11-26). For a tool on mains that would change the mains rule above, which holds
  until Jon decides.
