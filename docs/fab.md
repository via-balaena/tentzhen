# The open fab, and the town around it

Project #4 (Jon, 2026-11-24) is "a fully open source ASML/TSMC engineering project". It is built
up to scrappily and in public, to show what is possible.

- **What the fab is for:** it builds computers that resolve conflict before it happens. They are
  the chips of project #3, which run simulations of trained agents more cheaply per game step
  than a GPU (`littlebit.md`, "What it is for" and "The goal").
- **The town:** a town grows around the fab, the way brownfield-compute's town
  (YoungMoolahBaby/brownfield-compute) grows around its data center, and a city like Shenzhen
  grows from there. Tentzhen as a whole is to become "its own simulated shenzhen like city"
  (Jon, 2026-11-25; `vision.md`).
- **Safety comes first:** "the towns safety is 100% the most important thing" (Jon, 2026-11-24).
- **One formula sets how small it prints:** CD = k₁ · λ / NA. Every change to the stepper is
  placed on it ("Resolution: one formula").

Nothing here is built. Every step below is a proposal, and its claims are `unknown` until they
earn a grade. What already exists is in `prior-art.md`, "Open fabs, and chips made outside one".

## Safety first

Jon approved these rules on 2026-11-24, rule 3 as it is worded here. No step that handles
chemicals, heat, high voltage, vacuum or pressure starts outside them.

1. **No step starts without its safety plan.** The plan is written before anything is bought. It
   lists:
   - each hazard: chemical, heat, electrical, pressure, vacuum, light and waste;
   - the controls and the protective equipment for each;
   - what to do in a spill, a fire or an exposure;
   - who may do the step;
   - the codes it was checked against, fire, waste, zoning and exhaust, each with the date it
     was read, so that whether the step is legal where it runs can be checked (rule 3).

   Jon approves each plan in the session it is used (CLAUDE.md).
2. **Limits below the agent, as on the bench.** An AI may plan a run and log it. Heaters, pumps,
   high voltage and chemical dispensing sit behind interlocks it can't reconfigure: an
   over-temperature cutoff in hardware, an emergency stop, and fume detection that cuts power
   (`vision.md`, principle 5).
3. **Anything on mains is bought, listed and legal.** That covers hotplates, furnaces, pumps, and
   RF and sputter supplies. Each is listed by a recognised testing lab and used as sold, where it
   is legal to use there, and anything wired in is installed by a licensed electrician. The
   project designs, builds and wires no mains equipment, and writes no instructions for mains
   wiring. No agent switches mains power except through an interlock it can't override (rule 2).
   Hacker Fab's first goal is to "Make a DIY version of every nanofabrication tool". Here the
   tools on mains are bought instead (Jon, 2026-11-24: "id say its ok as long as its legal";
   CLAUDE.md).

   When a bought tool is what stops the next stage of closing a gap, it is raised with Jon:
   whether to engineer and make a version of our own, "a fraction of the cost and meets every
   safety mark as well" (Jon, 2026-11-26). Until Jon decides, this rule holds as written.
4. **Never here:**
   - toxic and pyrophoric gases: silane, phosphine, arsine, diborane and chlorine;
   - chlorosilanes;
   - developers made with TMAH, which is toxic through the skin. A sodium or potassium hydroxide
     developer is used instead.

   Dopants come as liquids spun onto the wafer. Hacker Fab's repositories include work on such
   spin-on dopants (`prior-art.md`).
5. **Hydrofluoric acid comes last, under a plan of its own.**
   - Hacker Fab's transistor process etches oxide with it, as buffered oxide etch.
   - Hacker Fab's procedure for that waste guards against "toxic fluoride exposure".
   - The first steps don't use it at all.
6. **The neighbours' safety too.** Chemical storage, wastewater and exhaust are written up the way
   brownfield-compute writes up water and air: against public limits, with the uncertainty stated.
7. **A town fab brings its own safety office.** All ten Hacker Fabs in its GitBook's list are at
   universities. Its waste procedure for buffered oxide etch names the "HackerFab Wet Chemistry
   Lab - ESC 232", and no university. A fab in a town has no university's safety office behind
   it, so it needs its own. How the Hacker Fabs share that work with their universities is
   `unknown` here.

## Resolution: one formula

How small a lithography tool prints comes down to one equation, as ASML states it:
"CD = k1 • λ / NA" (asml.com, "The Rayleigh criterion", read 2026-12-03).

- **CD** is "the critical dimension, or smallest possible feature size".
- **λ** is the wavelength of the light.
- **NA**, the numerical aperture of the optics, defines "how much light they can collect".
- **k₁** "is a coefficient that depends on many factors related to the chip manufacturing
  process", and "The physical limit lithography is k1 = 0.25".

Its counterweight is the depth of focus, DOF = k₂ · λ / NA², where k₂ is another process factor
(Wikipedia, "Photolithography", read 2026-12-03). A wider lens resolves finer lines, but leaves
the chip less room to be out of focus, by the square of NA.

So the stepper has three levers. λ and NA come from its parts and CD is measured; k₁ is worked out
from those three, never assumed. A CD given as "≤" is a maker's upper bound, so its k₁ is one too.
Most of the sources don't say whether their figure is one line's width or half the pitch of dense
lines, and Wikipedia's article calls CD the half-pitch. Each row is as its source gives it; ours
will give each as a row of its own, saying which in "CD is". A test holds each k₁ to its row, and
each row to ASML's limit of 0.25, except a row of one line's width, since ASML's page doesn't say
which CD its limit is for (`the_fab_spec_s_k1_is_worked_out_from_its_rows`).

| tool | λ | NA | CD | k₁ | CD is | source |
|---|---|---|---|---|---|---|
| Hacker Fab's stepper | 410 nm | 0.25 | 2 µm | 1.22 | developed, in resist | arXiv 2510.15082v2, Table 1 and Equation 1 |
| Toronto Hacker Fab's stepper | 400 nm | 0.25 | 1.1 µm | 0.69 | modelled; nothing built | uofthackerfab/lithography-stepper-3d-cad at 631a33b3, `README.md` |
| ASML TWINSCAN XT:400M | 365 nm | 0.65 | ≤ 350 nm | ≤ 0.62 | the maker's; 220 nm "with an optional hardware add-on" | asml.com, read 2026-12-03 |
| ASML TWINSCAN XT:1060K | 248 nm | 0.93 | ≤ 80 nm | ≤ 0.30 | the maker's | asml.com, read 2026-12-03 |
| ASML TWINSCAN NXT:2150i | 193 nm | 1.35 | ≤ 38 nm | ≤ 0.27 | the maker's | asml.com, read 2026-12-03 |
| ASML TWINSCAN NXE:3800E | 13.5 nm | 0.33 | 13 nm | 0.32 | the maker's | asml.com, read 2026-12-03 |
| ASML TWINSCAN EXE:5200B | 13.5 nm | 0.55 | 8 nm | 0.33 | the maker's | asml.com, read 2026-12-03 |

The two steppers' rows name the same LED, Lumileds L1F3-U400200012000: Hacker Fab gives it as 410
nm, and Toronto's `docs/optics.md` as 400 nm "from the LED part number". Its datasheet wasn't read,
so which is right is `unknown`.

What the table says, lever by lever:

1. **k₁ first: Hacker Fab's stepper prints at twice what its optics resolve.** By its paper's own
   Equation 1, CD = 0.61 · λ / NA, its 410 nm light and 0.25 NA give "a theoretical critical
   dimension (CD) of 1 µm"; it prints 2 µm, a k₁ of 1.22, where every ASML tool in the table is at
   0.62 or below. What makes up the difference (vibration, focus, dose, the resist, the lens's own
   faults) has not been measured apart: `unknown`. Closing it changes neither λ nor NA. It is what
   "Improving Hacker Fab's stepper" works on, vibration first. What a perfect lens alone images is
   simulated ("A perfect lens, simulated", below).
2. **Then NA.** Toronto Hacker Fab's design keeps NA 0.25. Its mirrors land 0.54 µm apart on the
   chip, and its model's spot of light from each is larger: "Thus the objective sets the smallest
   detail, not the mirrors" (its `docs/optics.md`). CD falls as 1/NA, and the depth of focus as
   1/NA². At Hacker Fab's 410 nm and its k₁ of 1.22, an objective of NA 0.4 would give 1.25 µm, and
   keep (0.25 / 0.4)² = 0.39 of the depth of focus at NA 0.25, at the same k₂. That is arithmetic
   from the two equations, not a measurement. Whether an objective of NA 0.4 keeps 10×, and so the
   field, is `unknown` here.
3. **λ last.** The XT:400M's 365 nm comes from a "Mercury vapor light source"; below it are 248 nm,
   193 nm and EUV's 13.5 nm. Reducing the wavelength "requires new lithography machines with new
   light sources – as well as new (optical and resist) materials and new processes" (ASML, "The
   Rayleigh criterion"). How far down this budget goes is `unknown` (`fab/stack.toml`, its first
   lithography row).

**A perfect lens, simulated.** What the lens alone images is simulated in our fork of Martin
Peck's lithography simulator, highuvlith (`prior-art.md`, "Simulating the stepper's image"). The
lens is perfect, of NA 0.25 and in focus; the light is of one wavelength, and its intensities add,
as in Toronto Hacker Fab's model, which its `docs/optics.md` estimates is "correct when the
projector light cone is much wider than the cone that the objective accepts". The LED's
wavelength is `unknown` (above), so each figure is at Hacker Fab's 410 nm, with Toronto's 400 nm
in brackets:
- Endless equal lines and spaces 0.54 µm wide, one of Toronto's mirrors, reach a contrast,
  (brightest − darkest) / (brightest + darkest), of 0.17 (0.19), and 1.08 µm wide reach 0.67
  (0.69). Through an objective of NA 0.4 (lever 2), they would reach 0.53 and 0.82 at 410 nm.
- A lone square one mirror on a side peaks at 0.29 (0.30) of full brightness, under the half at
  which Toronto's model has the resist exposed, and a square two mirrors on a side at 0.70 (0.72).
- Toronto's figure of five lines (`docs/img/optics_sim_2_lines.png`) gives lines 1 to 4 mirrors
  wide contrasts of 20, 70, 83 and 86 % at 400 nm; endless lines, as above, come out 0.6 to 1.8
  points under these. Its lines are 40 mirrors long. Its method, read in its `optics/simulate.py`
  and written again in the fork's tests, gives 0.2013, 0.6999, 0.8251 and 0.8558 on them, and the
  fork's imager, given the same lines, rounds to the same percentages.

These are `tested`: in via-balaena/highuvlith at 88b5a455,
`crates/highuvlith-core/tests/dmd_stepper.rs`, by `mirror_lines_against_torontos_figure`,
`an_objective_of_na_0_4`, `a_square_of_one_mirror_stays_below_half_brightness` and
`torontos_figure_is_its_method_on_lines_40_mirrors_long`; and here, all but the four figures of
Toronto's method, by `the_fab_spec_s_perfect_lens_figures_are_worked_out_again`, which works them
out again from the lens's transfer function. The lens's own faults, the LED's spread of wavelengths,
the projector's real cone and the resist are not in the simulation, so it does not split lever 1's
factor of two by itself: step 4a measures the image, through the stepper's own camera.

**How each change is judged.** A change to the stepper becomes a new row. Its λ and NA come from its
parts, its CD is measured on a calibration target (steps 4a and 4b), and its k₁ is worked out from
them. A smaller CD is better, and k₁ says where it came from: a lower k₁ at the same λ and NA is a
better process. A higher NA shrinks the depth of focus by its square, so focus is measured with it
(step 4a). Overlay between two layers is the other half of the score ("Judged by overlay, and by
k₁").

## What it builds, and why fidelity matters

A simulation predicts a conflict only if its agents act as the trained ones do. That is why
project #3 judges a compressed policy by the behaviour bar, not by score (`littlebit.md`,
"Whether a student plays as the teacher does").

In Clean Up, zapping is the conflict, and the compressed students already get it wrong both
ways. These are `behaviour.py`'s figures, one training run each, and `unknown` (`littlebit.md`):

- **Fewer zaps:** w8-dense-r4 at 300 epochs and w8-all-r4 after one step of DAgger zap 5 to 9
  fewer times a game than the teacher (`littlebit.md`, "Longer training, and one step of
  DAgger"). Hardwired as they are, they would show a more peaceful society than the trained
  agents make.
- **More zaps:** the 20-epoch w8-all-r4 zaps 7.5 more (`littlebit.md`, "A recipe that makes a
  faithful student"). It would show a more violent one.

So the fab builds two kinds of chip, for two purposes:

- **Silicon, for the cost goal.** It starts with open-PDK shuttles, and later uses our own process.
- **Printed, to show what is possible.** These are thin-film transistors on glass or plastic, a
  home-made chip with a trained network built in. They run at kilohertz, so they aren't the cost
  goal.

A p-bit chip, project #6's last step, would be made on the silicon track too (`pbits.md`).

## The steps

### Silicon

| step | what | needs | passes when |
|---|---|---|---|
| 1 | a network hardwired on the i9 | the bench's i9 | now (`littlebit.md`) |
| 2 | our design made on a shuttle, on an open PDK | a shuttle slot, which costs money: Jon's decision | the chip computes what the golden model does |
| 3 | test gear: probe station, microscope, curve tracer | project #1's bench | it measures a bought transistor's curves |
| 4a | lithography without resist: a maskless stepper on Hacker Fab's open design, its image measured through its own camera on a calibration target | the stepper, bought in the order "Value engineering" gives (Jon's decision); the enclosure with its UV interlock (rule 2); a safety plan for its near-UV light, and for the soldering and hot plate its LED board's build uses (rule 1); no resist or developer | the smallest line its image resolves, as finely as its camera sees, 586 nm a pixel at the chip on V2.1 (its build page); its focus, distortion and stitching; and k₁ worked out ("Resolution: one formula") |
| 4b | lithography in resist: the same stepper, patterning photoresist on bought wafers | resist and a hydroxide developer, under its safety plan; no acids or furnace | the smallest line it prints and its k₁, and its overlay error between two layers, measured on a calibration target |
| 5 | NMOS transistors on bought wafers | a furnace, spin-on dopant and hydrofluoric acid, each under its safety plan | measured threshold, leakage and yield |
| 6 | a small chip: a hardwired network of a few hundred to a thousand transistors | step 5's process | it computes what the golden model does |

Hacker Fab's lithography stepper costs about $3,000. Its paper gives "an optical resolution of under
2 microns" in its abstract, and 2 µm developed in its Table 1 (arXiv 2510.15082v2). Hacker Fab's
March 2026 update reports NMOS chips of 952 transistors each, with 5 µm gates, a 1.26 V threshold
and 94 % yield, from over 1,500 transistors made by eight students. Both are their figures, read in
their own text (`prior-art.md`).

Toronto Hacker Fab, "A student-run project at the University of Toronto" (hackerfab.ca, read
2026-12-03), is designing one for "<1 µm features", with a 10× objective of NA 0.25 and a 1080p
micromirror chip. Its README said that day: "The current work is CAD and simulation. The printed
parts have not been printed or fit-tested yet, and there are no measured exposure results in this
repo." GitHub's API gives its repository no licence of its own (it carries the Open
Micro-Manipulator's, as `cad/data/LICENSE-MicroManipulatorStepper`), so it is read and cited here,
not copied; whether to ask for one is Jon's (below). Hacker Fab's paper bases its stage on 0x23's
Open Micro-Manipulator "with several improvements", and Toronto's design uses it too. That licence
is MIT's text, widened to its hardware design and "concept", and its notice goes in "products or
derivative works based on the presented concepts, designs, or arrangements, even if the original
design files are not directly used" (`prior-art.md`).

### Printed

| step | what | passes when |
|---|---|---|
| P1 | thin-film transistors of metal oxide or organic semiconductor, made at a few hundred °C on glass or plastic | measured transistor curves |
| P2 | a tiny classifier hardwired into printed logic, as the printed-ML papers do | it computes what the golden model does |

PlasticARM, a 32-bit Arm processor in metal-oxide thin-film transistors on plastic, shows that
thin-film logic can reach 18,334 gates. It was made in PragmatIC's fab, not printed at home
(`prior-art.md`). Each step's safety plan comes first, as above.

### Materials

These come after the silicon track's step 5, once transistors work on bought wafers:

- **M1, our own silicon.** Float-zone refining of bought metallurgical or upgraded metallurgical
  silicon. It needs no crucible, and the same devices are compared on it and on bought wafers.
- **M2, our own silica.** High-purity silica made from ordinary sand by the water-glass route,
  where the metals are removed while the silica is still a liquid. Its purity is measured by
  ICP-MS at an outside lab. This is the way around the crucible-grade quartz that, by CRU's
  account, only two producers at Spruce Pine make at scale.
- **M3, smelting.** Quartz to metallurgical silicon in an arc furnace, the heaviest step, last.

### Software

A "slicer" turns each layer of a chip's layout into the stepper's exposures, the way a slicer
turns a model into a 3D printer's paths. It would be written in Rust. Hacker Fab's stepper software
(hacker-fab/stepper, MIT) comes first, read before anything is written.

The image that a perfect 10× objective of NA 0.25 forms of Toronto Hacker Fab's micromirror chip,
in light whose intensities add, as in Toronto's model, is simulated in Rust with highuvlith, Martin
Peck's lithography simulator (MIT), in our fork, via-balaena/highuvlith, which adds that stepper
as a preset held by its tests ("Resolution: one formula"; `prior-art.md`, "Simulating the
stepper's image"). The resin printer's projector ("Value engineering") is not in it.

## Improving Hacker Fab's stepper

Jon asked (2026-11-24) whether CortenForge could make an improved version of Hacker Fab's
stepper. What follows is a proposal: nothing is built yet, and of its optics only the image
through a perfect lens is simulated ("Resolution: one formula"). Its sources are in `prior-art.md`,
"Open fabs, and chips made outside one".

**What limits it, by Hacker Fab's own pages:**
- **Vibration.**
  - V2.1 lists a "Vibration susceptibility" of "1.2 µm (when built onto optical table)".
  - The closed-loop nanopositioner it now recommends reached "~1um resolution but highly
    affected by vibration", against a goal of 100 nm.
  - Tennis balls helped "but it was not enough". They have "many theories" but "not enough
    scientifically rigorous testing", and they measure the vibration from camera video, so they
    are "limited by the fps of the recording camera".
- **The projector.**
  - It is a colour projector modified for UV, so it emits "a small but noticeable amount of UV
    even when not actively imaging".
  - Pop-ups from the computer's operating system get imaged onto the chip.
  - Its TI evaluation module, the largest item in the $3,012.13 build, was out of stock everywhere
    in May 2025.
- **A small field.** An exposure is 1.04 × 0.58 mm, and chips up to 1 cm are stitched from many
  exposures. V2's figure for that stitching is 5 µm, and they mark it unverified.
- **Firmware.** An axis sometimes stops responding, and homing sometimes fails.

**Where CortenForge fits:**
1. **Vibration first.** The model is V2.1, built from its open CAD (hacker-fab/stepper_cad, in
   FreeCAD):
   - **The physics:** rigid bodies in sim-core, and the parts that flex as finite elements in
     sim-soft. The model is shaken by the floor and by the motors' steps.
   - **What it gives:** the one figure that blurs a pattern, the objective's motion relative to
     the chip.
   - **The tuning:** sim-opt's optimizers adjust where the posts go, how thick the plates are,
     and the mass and damping. cf-design and the mesh crates then make the parts.

   CortenForge calls its sim crate a "differentiable co-design toolkit". FleXstage, a levitated
   stage built for chip manufacturing, designs structure and control together because bandwidth
   "is limited by the first structural resonance frequency of the stage".

   Its likely gaps come from brownfield-compute's findings: no beam elements, and isotropic
   materials only. No modal solver shows in the crates' descriptions, so resonances would come
   from stepping the model and taking its spectrum. Each gap would go in `docs/CORTENFORGE.md`,
   as brownfield-compute logs its own.
2. **The stage's control loop,** tuned in sim-core before a part is made. The firmware's failures
   are not CortenForge's to fix. They would be a Rust state machine checked with Kani, as the
   bench's limit enforcer is.
3. **Later, a magnetically levitated stage,** which has no backlash and no stick-slip.
   - cortenforge-cfsem's planar conveyor already levitates movers on a coil grid. cfsem computes
     the fields and forces, and CortenForge the dynamics and control.
   - Exposure-tool patents describe wafer stages driven by "a moving-magnet-type planar motor of
     the magnetic levitation method".
   - The hard part is sensing the stage's position to well under a micron.

**Measured, so the model can earn a grade.** The bench's digitizer could read an accelerometer
far faster than a camera takes frames. A real stepper's vibration, measured that way, would check
the model. Until then the model's figures are `unknown`. Measuring needs a stepper, either built
here (about $3,000, Jon's decision) or measured with a Hacker Fab.

**Judged by overlay, and by k₁.** Each change to the stepper is judged by its overlay error between
two layers and by its k₁ ("Resolution: one formula"), measured on a calibration target before and
after the change (steps 4a and 4b).

**Where it doesn't fit: the projector.** CortenForge has no optics. The projector's problems, and
the stage's timing, point at the i9 instead.

**Where the i9 comes in.** It would be the stepper's real-time controller, doing three jobs that
a PC, an Arduino and the projector's own board each do today:

1. **The light.**
   - The i9 switches the UV LED on only for an exposure, timed to its clock, so nothing leaks
     between exposures.
   - It can only ask for light. The interlock that cuts the LED's power, when the enclosure opens
     for one, stays in hardware the i9 can't override (rule 2).
2. **The image, with no operating system in its path.**
   - The slicer's frames go from the PC into the i9's memory, and the i9 shows the projector one
     frame for each exposure. No pop-up can reach the chip.
   - Hacker Fab's $250 option for this is a whole Elegoo Mars 4 DLP resin printer, taken apart
     for its DMD projector, which has only a 405 nm LED. The printer's own board takes only
     resin-printer files.
   - OpenMLA calls buying the printer "The easiest and cheapest way to source the projector".
     The projector alone can come from its maker, Anhua, at "a premium".
   - OpenMLA's controller, a hat for a Raspberry Pi Zero 2, sends images over SPI to the TI
     controller on the projector's own board, the DLPC1438.
   - So the micromirror chip needn't be driven without TI's controller: the projector has one, and
     it can be fed directly. The i9 would do the hat's job.
   - This would also replace the TI evaluation module that is out of stock.
3. **Motion, and exposures timed to it.**
   - The i9 runs the stage's loop and sequences each exposure: step, settle, expose.
   - With an accelerometer on the digitizer's ADC, it waits to expose until the measured
     vibration has died down. That is a cheap fix for the stepper's largest problem, and it needs
     no mechanical redesign first. OpenMLA's board breaks out pins for exposing "based on some
     sensor readout".
   - The same measurement could shape each move so the frame rings less. Klipper does this for
     3D printers, calling it input shaping, from an accelerometer's measurement of the printer's
     resonances (Klipper3d/klipper, `docs/Resonance_Compensation.md`). Klipper is GPL-3.0 and
     this repo is MIT or Apache-2.0, so the method is taken from its docs, not its code. Whether
     it shortens the stepper's settling is `unknown`.
   - V2.1's build drives its stage with GRBL on an Arduino, whose settings Hacker Fab ties to its
     backlash. The paper's stepper bases its stage on the Open Micro-Manipulator, and its "Motion
     control runs on a Raspberry Pi Pico 2 (RP2350); however, any sufficiently strong MCU should
     suffice" (arXiv 2510.15082v2). Which of the two the i9 replaces, or works beside, is open. The
     gateware would be checked as the bench's cores are, with SymbiYosys and cocotb.

**What stays on the PC:** the camera and its fiducial detection (RF-DETR), which does the
alignment, and the slicer.

It is the same board as the digitizer's and LittleBit's, with the same tools. Every bitstream
load still needs Jon's OK (CLAUDE.md). Nothing here is built or tested on an i9.

### Value engineering

The aim is to spend less where it doesn't buy quality, and more where it does. The figures are
Hacker Fab's own: the total its V2.1 page states, and the prices on its page of other projectors.
Shops' per-item prices are left out (CLAUDE.md). Nothing has been priced or bought here.

**Where to save:**

| item | what it does | instead | saves | what it does to quality |
|---|---|---|---|---|
| the TI evaluation module, the largest item | the image | a whole resin printer, taken apart for its projector, fed by the i9 | about $1,050: Hacker Fab prices the TI alternative at $1,300 and the resin printer at $250 | **better:** no stray UV, no pop-ups, in stock. **Worse:** its 0.3" chip, against 0.47", gives each exposure about 40 % of the area, if the optics are the same (the ratio squared). So there would be 2.4 times as many stitched exposures. Its resolution through V2.1's optics is `unknown` |
| the camera | alignment and inspection | a cheaper camera with a smaller sensor, behind a reduction lens of about $50, which Hacker Fab says was tested at UC Irvine | depends on the camera | **a risk:** alignment rests on it, and so does step 4a's measure, since a reduction lens "to increase the effective FOV" spreads each pixel over more of the chip. Decided after measuring what the alignment needs |
| the Arduino and its CNC shield | the stage, through GRBL | the i9, already here | a little | **better:** no GRBL settings to tune. The stepper-motor drivers stay |
| the Thorlabs tubes and adapters | the optical path | generic tubes and adapters with the same SM1 thread | `unknown`: Hacker Fab's Thorlabs list gives part numbers, not prices | **neutral**, if the beamsplitter, the cube and the post stay Thorlabs. They set alignment and stiffness |
| the 10× objective | with the light, sets the smallest line the optics can image: 1 µm at 410 nm, by Hacker Fab's paper ("Resolution: one formula") | keep it, or upgrade it (below) | — | — |

**Where to spend, in order:**
1. **An enclosure with a UV interlock.** Safety comes first (rule 2), so it isn't optional. It
   also keeps out room light, dust and air currents, and steadies the temperature.
2. **A calibration target,** chrome on glass, with resolution and grid patterns. Without one,
   resolution, distortion and stitching can't be measured. Hacker Fab marks its stitching and
   overlay figures, 5 µm, unverified. The smaller projector makes stitching matter 2.4 times as
   much.
3. **Measuring vibration:** an accelerometer read by the bench's digitizer. It is what exposures
   would be timed to.
4. **Vibration fixes,** in this order:
   - isolation feet, or a used optical breadboard;
   - a direct mount for the projector, as Hacker Fab suggests;
   - a stiffer frame, from the CortenForge model.
5. **The closed-loop nanopositioner** Hacker Fab now recommends.
   - Its magnetic encoders (MT6835) are read over SPI, which Hacker Fab says needs wires under 25
     cm.
   - The i9 could read them from close by.
6. **A better objective,** with a higher numerical aperture: sharper, and less distorted at the
   edge of each exposure, so it stitches better. Its price is `unknown`.
7. **An inspection light that doesn't expose the resist,** red or amber. The resin-printer
   projector has only its 405 nm LED.

**What to do, in order (the recommendation):**
1. **Now, with nothing bought:**
   - Ask Hacker Fab whether anyone has measured resolution through the resin-printer projector.
     That is the swap's largest unknown.
   - The vibration model, from the open CAD.
   - The i9's SPI link to the projector's TI controller (DLPC1438), in simulation. It would be
     checked with cocotb against what TI's documentation and OpenMLA's MIT-licensed code say the
     controller expects.
2. **The first purchase, Jon's decision: a whole Elegoo Mars 4 DLP resin printer, about $250,
   taken apart for its projector.**
   - The $250 buys the whole printer, not a projector alone. Hacker Fab's option and OpenMLA's
     controller both take the projector out of the printer, and OpenMLA gives the steps.
   - Its safety plan comes first, since 405 nm light is an eye hazard (rule 1).
     - OpenMLA's board takes the printer's own 12 V supply at a barrel jack, so the work on the
       projector is at 12 V. The plan checks that the supply is a separate adapter, so that taking
       the printer apart opens nothing on mains (rule 3).
     - No resin is used, which keeps the resin's chemical hazard out.
   - It comes with an inspection light.
   - The i9 drives the projector on the bench. The checks: the image arrives whole, and the LED
     lights only during an exposure.
3. **Then the stepper,** with the savings spent on the list above, the enclosure and the
   calibration target first.

This order puts the largest saving, and the largest unknown, in the cheapest test. Nothing more is
bought until the free work says it is worth it.

## Hacker Fab's other tools

Jon, 2026-11-25: "even though these are already at hackerfab, its still a good idea to apply our
engineering to them if we see something that can be both better and more economical ... theres a
large gap between what they have and what the state of the art is."

So a tool Hacker Fab already has is a candidate, not a reason to leave it out. Each one below:
- is a proposal, `unknown` until it earns a grade;
- is compared with Hacker Fab's own version, on a measure named before the work starts;
- is judged by Hacker Fab's own goals too, among them "Low cost" and "Highly sourcable
  materials", so that any Hacker Fab can rebuild it.

The safety rules still decide which tools can have a version of ours. RF and sputter supplies,
furnaces, hotplates and pumps stay bought (rule 3). A tool on vacuum, gas, RF or high voltage
runs only under its safety plan (rule 1).

The sources are in `prior-art.md`, "Open fabs, and chips made outside one" (searched
2026-11-25).

**The gap, row by row,** is `fab/stack.toml`, and tentzhen.com's fab page shows it (`site/fab/`).
Each row sets Hacker Fab's figure beside the industry's, quoting each source, with the gap and
Tentzhen's route across it. Where both sides have a number, the warehouse works the gap out
(`gold.page_fab`).

**1. The sputter tool's control station, in Rust.**
- **Hacker Fab's:**
  - Pressure control, a state machine and a PI loop, is moving from an Arduino Uno to a Pico 2
    (RP2350). Its board is ordered, not yet tested.
  - "safety interlocks" are on its list for later versions.
  - Its software is to follow SputterOS (Apache-2.0), a "Deterministic C++17 microkernel
    framework for safety-critical nanofab system control" with "multi-tier safety interlocks".
- **Ours:** Jon: "if we wanted to build a tockOS/embassy version of the sputterOS pico2w impl of
  theirs, and see which was better, that's fine with me." Hacker Fab's page names the Pico 2; the
  Pico 2 W has the same RP2350. Since the chip is the same, the comparison is not about price.
- **Judged by,** with both versions driving the same simulated chamber before either touches a
  real one:
  - whether each holds the same pressure set points;
  - what each does when a device stops answering, as their pressure gauge's RS-485 link did;
  - what is checked: Kani on our interlock logic, as on the bench's enforcer, against SputterOS's
    own tests;
  - whether a fault in the process logic can reach the interlocks.
- **Tock, then Embassy** (Jon, 2026-11-26: "Tock then Embassy if Tock doesnt fit the application
  well"). The station is written on Tock first. If Tock doesn't fit it, the reason is written
  here and the station moves to Embassy (CLAUDE.md, "Language policy"). UMSH's own firmware,
  which the mesh uses until a Tock port runs, is built on Embassy (`mesh.md`).

**2. One interlock design, for every tool.**
- **Hacker Fab's:** its tools run on different controllers:
  - an Arduino Uno, then a Pico 2, for the sputter tool's pressure;
  - a Teensy 4.1 for the impedance matcher, and another for the quartz-crystal thickness monitor;
  - an Arduino Nano on V3's interferometer;
  - GRBL on an Arduino for V2.1's stepper stage, and a Pico 2 for the paper's;
  - a Raspberry Pi hat for the resin printer's projector;
  - an STM32 and a Pi for the Raman spectrometer.
- **Ours:** one design across the tools, in the bench's pattern: limits held below the agent, and
  the last word in hardware (rule 2). The sputter station above would be its first tool.
- **Judged by:** whether a Hacker Fab can rebuild it from common parts.

**3. Reading the stage's interferometer.**
- **Hacker Fab's:** "Stepper V3 - WIP", last edited 2024-03-15, measures the stage with a 593 nm
  Michelson interferometer. Its photodiode goes through a transimpedance amplifier to "an
  Arduino Nano".
- **Ours:** the digitizer's ADC reads the photodiode, on the same i9 that runs the stage's loop
  ("Where the i9 comes in", above).
- **Judged by:** the smallest stage motion each resolves, on the same stage.

**4. The impedance matcher.**
- **Hacker Fab's:**
  - It is a "Working prototype". A Teensy 4.1 reads forward and reflected power from an
    off-the-shelf VSWR meter and averages 300 samples.
  - It finds the match by coordinate descent: it steps a capacitor, measures the change and
    steps again.
  - Rated for 100 W of forward power, it holds about 1.2 VSWR once stable and matches in about
    5 seconds from startup. It costs $636.65.
- **Ours:**
  - The digitizer samples a directional coupler's two outputs before they are rectified. That
    gives the reflection's phase as well as its size.
  - Phase and size together give the impedance the matcher sees, so the capacitors could be set
    from it instead of found by stepping.
  - The sputter tool's radio supplies 14 MHz, by its page; the matcher's page says 13.56 MHz.
    Whether instrument #1 samples either well is `unknown` until its bandwidth is measured
    (`scope.md`).
- **Judged by:** time to match, and the VSWR held, on the same chamber, under the sputter tool's
  safety plan. Hacker Fab's page puts the network's maximum at 200 V peak to peak.

**5. Film thickness, from a fitted model.**
- **Hacker Fab's:**
  - Spin-on glass is measured by matching a spectrometer's curve to calibration graphs:
    "Determine which shape your graph most closely resembles".
  - The furnace's oxide is read from a colour chart.
- **Ours:** fit the same spectrum to the physics of thin-film interference, written as a golden
  model in Rust with its tests. It needs no new hardware and carries no hazard.
- **Judged by:** the fit's thickness against another method's on the same film. Hacker Fab has a
  profilometer procedure.

**6. The source-meter and the probe station.**
- **Hacker Fab's:**
  - Three Analog Discovery 3s serve as source-meters.
  - The probe station is built on bought XYZ stages. It senses the probe's touch with a piezo
    sensor, still in progress.
- **Ours:** instrument #1 where an Analog Discovery 3 is used, and its ADC on the touch sensor.
  This is step 3's test gear ("The steps", above).
- **Judged by:** the same transistor's curves, taken on both. Instrument #1's price is `unknown`
  until it is built.

**Not read yet,** beyond their repositories' descriptions:
- UW's board for mass-flow controllers;
- the low-cost atomic force microscope (hacker-fab/afm);
- the tube furnace's controller code;
- SputterOS's own code.

## Running the fab: lots, recipes and tools

Read 2026-11-26. Jon's Claude session of 2026-11-26 listed the records an industrial fab keeps
beside its tools, to be checked against what Hacker Fab already has (`makerspace.md`, "Where this
came from"). Its route: read Hacker Fab's GitBook, join its Discord, map what exists against the
list, and lead with one small working tool rather than a critique. Hacker Fab's README says "We
communicate over Discord"; joining is a step on Jon's own account.

**Hacker Fab's process database comes first.** Its GitBook (`fab-toolkit/database-build/README.md`
at bd1eef57) describes db.hackerfab.org, a Django site hosted on AWS. Its code is
hacker-fab/data-management (MPL-2.0, last commit 2025-05-04, ae5436a3).
- **Built, as the page tells it:** "chip pages" that "show every process done to a chip", and
  input forms with "prefilled default values for standardized parameters in our primary NMOS
  process".
- **Planned, in the page's future tense:** a "chip profile" that the chip creation page "will
  also have". A job queue on AWS, from which a Raspberry Pi beside each tool, the spin coater
  first, "will pull jobs" (`machine-integration.md`).
- **In its `models.py`:** a chip is a number, with an owner, a university, a creation time, a
  starting material, notes and its I-V curves. Each process is a table of its parameters and the
  step's time. No field is named for a lot, a batch, a recipe, a version, a yield or a wafer (a
  case-insensitive search of the file).

| practice | Hacker Fab, as read | Tentzhen's records today |
|---|---|---|
| a run card: every step a chip went through, with its parameters | its chip pages, and a table per process | a measurement record names the hardware revision, the gateware and firmware hashes and the toolchain versions (`lab/records/`) |
| lots: chips that move through the steps together | no lot field | none |
| recipes under version control | NMOS defaults in its input forms | the repo is in git; no fab step has a recipe file yet |
| statistical process control | not read | none |
| test structures and yield | 94 % yield in its March 2026 update ("The steps", above); how yield is tracked, not read | none |
| the same process at every site | ten Hacker Fabs share one GitBook; whether their processes are matched, not read | none |
| tool qualification and maintenance logs | a tube-furnace malfunction log, dated by hand (`fab-toolkit/tube-furnace/malfunction-log.md`) | the append-only lab log of hardware actions (`lab/log/`) |
| root-cause analysis | not read | none |
| chemicals and consumables by lot | a page per material (`fab-toolkit/chemicals-materials/`); whether lots are kept, not read | none |

"Not read" leaves Hacker Fab's side `unknown`, not absent. The small working tool is the
makerspace's stores (`makerspace.md`): they keep parts by bin first, then chemicals by lot, then
wafers by lot. Each is a proposal, `unknown` until it earns a grade. Wafer lots would be built
where Hacker Fab's database can take them, written to it or beside it, once its code has been
read.

## Security

The fab's security, for every computer in its building, has its own spec: `fab-security.md`.

## Later: a gradiometer, engineered with CortenForge

Jon, 2026-11-25: "the gradiometer is from cortenforge. its a goal of mine to use cortenforge to
engineer one in the future."

CortenForge's study (via-balaena/CortenForge, `docs/studies/gradiometer`) is of a
"room-temperature MEMS gravity gradiometer".
- **Status:** "Conditional GO" for "the large-anomaly / void niche", with "No code written yet".
- **Scope:** it leaves "etch-process physics, circuit synthesis, DAQ firmware" out of CortenForge.
  Etching is the fab's kind of work, and reading out an instrument is the bench's.

Whether our process could make its parts is `unknown`.

## The town

- **The centre is the fab, together with what made Shenzhen:** a parts market, PCB fabrication
  and assembly, a machine shop, and the bench's test gear. The fab alone is a lab of a handful of
  people, not a town's anchor; that is a judgment, `unknown`.
- **Its buildings use brownfield-compute's building tools, shared rather than copied.** The Homer
  City analysis stays in brownfield-compute, whose reports serve its townships.
  - Where a tool belongs in CortenForge, it goes there as a suggestion. Brownfield-compute's own
    `docs/CORTENFORGE.md` already lists several, from routing to IFC export.
  - Here CortenForge is used through its published crates, as an end user, with what's missing
    logged in a `docs/CORTENFORGE.md` of this repo's own, not written yet, once code meets it.
- **Sites with a big grid connection suit the heaviest steps.** Brownfield-compute's retired
  coal plants are an example, and smelting is the step that would need one.

## Open decisions, Jon's

- Brownfield-compute's building work: shared or moved, and in which language here, since
  CLAUDE.md keeps long-lived code in Rust.
- Upstream: whether via-balaena/tentzhen takes the wider scope.
- The training's compute (`littlebit.md`, "The training needs more compute").
- Whether the hub may send alerts out of the lab network while no one is there
  (`fab-security.md`, "The network"). CLAUDE.md keeps the lab network closed without approval.
- Whether to ask Toronto Hacker Fab to license its stepper's design, in Jon's own words, and
  whether step 4a's stepper is bought and built, after the resin-printer test that "Value
  engineering" puts first.
