# Bucket-brigade QRAM on a superconducting processor

A note in Tentzhen's [observatory](research.md): a frontier result out of reach for us now, kept for
what it teaches. It summarises Shen et al., "Experimental realization of the bucket-brigade quantum
random access memory" ([arXiv:2506.16682](https://arxiv.org/abs/2506.16682), 2025; quant-ph; 23
authors, Zhejiang University and China Mobile Suzhou). Everything below is the authors' own result,
paraphrased; the numbers are theirs, measured on their hardware unless a line says the result is from
simulation. It was written from the paper's abstract and a structured summary, not from an independent
re-run, and the main text and the supplement's proofs were not read in full here. Tentzhen builds no
quantum hardware and has no plan to; this note is here because the engineering is shaped like ours — a
cheaper equivalent, noise kept local by design, and both verified — on the hardest possible substrate.

## Overview

The authors build a circuit-based bucket-brigade QRAM end to end on a 16-qubit superconducting
processor, as trees of two and three router layers (4 and 8 addressable data bits). Three techniques carry it: a gate decomposition for the routers that cuts circuit depth by more than 30%,
constant-depth teleportation links between layers, and an error-mitigation step that needs no extra
circuits. They then inject errors into single routers and show the damage stays close to the branch
where it happens — the property the bucket-brigade design was proposed to have. The abstract describes
experimental QRAM as "largely unexplored" before this work; it does not turn on a claim to be the
first, and this note does not make one.

## Why QRAM matters

QRAM (quantum random access memory) lets a quantum computer read classical data at a superposition of
addresses in a time that grows with the logarithm of the memory size:

```
    Σ_i a_i |i>|0>   ->   Σ_i a_i |i>|x_i>
```

given an address register in state Σ_i a_i |i> and a memory holding values x_i. Several proposed
quantum algorithms — in machine learning, quantum chemistry, and search and linear-systems routines
such as Grover and HHL — assume an efficient QRAM exists, and for many of them loading the data is
where the real cost sits. Whether those speedups survive the cost of building and running a QRAM is
one of the field's open questions; this paper is a step on the hardware side of it.

## How bucket-brigade works

A bucket-brigade QRAM is a binary tree of "quantum routers". A bus qubit enters at the root; each
address bit, taken one layer at a time, tells the routers on the active path which way to send the
bus, so it walks down to one leaf and copies that memory cell's value back up. For a superposition of
addresses the tree is in a superposition of paths at once.

```
                 bus in  (root)
                /              \
           router              router           layer 1  (address bit 1)
           /    \              /    \
      router   router     router   router        layer 2  (address bit 2)
       / \      / \        / \      / \
      x0 x1    x2 x3      x4 x5    x6 x7          memory cells
```

The design's appeal is that its query infidelity was predicted to grow only polylogarithmically with
the memory size, rather than linearly, because at any moment only the routers on the queried path are
doing much — so the architecture should tolerate noisy routers. That prediction is what the paper sets
out to test on hardware.

## What they built

- **The processor:** 16 transmon qubits on a 2-D square grid. The authors give median gate fidelities
  of about 99.96% for single-qubit gates and about 99.7% for the two-qubit CZ gate, and report the
  two-layer QRAM circuit as 41 CZ layers deep.
- **Cheaper routers.** A QRAM router only ever uses part of the controlled-SWAP (Fredkin) state space,
  so the authors searched for functionally equivalent unitaries that need fewer CZ gates. The best
  router they found uses 10 CZ gates against 16 for the CSWAP-based build, a 37.5% reduction, and
  overall they report more than 30% less CZ depth. Per operation, their router U′ costs 5 or 8 CZ
  against the Fredkin's 8 or 10, depending on the qubits' connectivity.
- **Teleportation between layers.** Laying a binary tree flat on a 2-D grid (an "H-tree") would need
  exponentially many ancilla qubits to carry signals between layers, which would break the
  logarithmic-depth promise. The authors use quantum teleportation to link layers in constant depth
  instead, at a measured teleportation fidelity of 0.994 ± 0.005. This used post-selection; classical
  feedforward is not yet implemented.
- **Error mitigation for free.** A router should end a query back in state |0>. After the query the
  authors measure the routers and discard any run in which a router is found excited. The check needs
  no extra circuits — it reuses measurements the device already makes.

## Results

Average query fidelity for the two-layer QRAM (4 data bits), raw and after the discard-based
mitigation, by how many address components are in superposition:

| address components | raw | mitigated |
|---|---|---|
| 1 | 0.694 | 0.800 |
| 2 | 0.644 | 0.782 |
| 4 | 0.595 | 0.750 |

The best mitigated two-layer figure, 0.800 ± 0.026, is the one the abstract quotes. For the
three-layer QRAM (8 data bits) they report query fidelity up to 0.604 ± 0.005. They also prepared a
GHZ entangled state through a QRAM query and report that the mitigation improved its fidelity by more
than 0.13. All of these are measured on the 16-qubit device.

## Error locality

This is the paper's central physics claim, and it is measured on hardware. The authors injected a
depolarizing error into one third-layer router at a time and watched how the query fidelity fell as
the injected error rate rose:

- on the **queried** path, the fidelity dropped with a slope of about −0.255 per unit error rate;
- on the **unqueried** paths, the average slope was about −0.021;
- on the **farthest** branch, about −0.005 — effectively immune.

So an error in one router mostly hurts a query that routes through it, and barely touches the rest of
the tree. The authors tie this to the routers' entanglement entropy falling with tree depth, which
they offer as the reason errors stay inside their own branch.

Beyond three layers the evidence is **simulated, not measured**: for trees of 2 to 9 layers under a
Pauli-noise model, the gate error that a fixed target fidelity can tolerate falls only as a power law
(exponent about −2.69) even though the qubit count grows exponentially with the number of layers, and
the supplement gives an analytic O(log³ N) scaling for the query infidelity under gate errors. These
are simulation and analysis, not device measurements.

## What's transferable

The hardware is out of reach; the engineering is not. Three moves in this paper are the same ones the
rest of this bench is built on:

- **Find the cheaper equivalent.** A QRAM router never uses the whole controlled-SWAP, so the authors
  spent only the part of the state space it needs and paid 10 CZ gates instead of 16. That is the same
  habit as building the instruments from cheap, generic parts (`scope.md`) rather than from what a
  catalogue says the job needs.
- **Tolerate noise by design, don't only fight it.** Bucket-brigade keeps an error near the branch it
  happened in, so the architecture degrades gently instead of all at once. Tentzhen's p-bits go
  further and make noise the computation itself (`pbits.md`); the shared idea is that a design can be
  built to live with imperfection rather than demand perfection.
- **Verify the property, don't assert it.** The locality is measured — injected error against fidelity
  slope — and the scaling is proved in the supplement, not asserted. That is the grade discipline this
  whole site runs on (`verification.md`): a claim carries how it is known.

None of this makes a quantum computer reachable here. It is the method travelling down from a frontier
machine to the cheap, classical things we actually build.

## Limitations

The authors are explicit that this is an early, small demonstration:

- **It is small:** 4 to 8 addressable data bits.
- **The qubit count grows exponentially with the memory size,** the standard obstacle for
  bucket-brigade QRAM. The authors propose spreading a QRAM across several chips linked by remote CZ
  gates built from shared Bell pairs, rather than one ever-larger chip.
- **The mitigation does not come free at scale:** discarding runs with any excited router gets
  expensive if applied at every layer, and the supplement analyses applying it only to the first few
  layers, which scales better.
- **The scaling claims past three layers are simulated** (Pauli noise), not measured, and the
  teleportation links relied on post-selection rather than feedforward. So the headline
  noise-resilience-at-scale result is an extrapolation supported by simulation and a proof, not
  something shown on a large device.

## The threat clock

The other reason to watch this is security, not capability. A large enough quantum computer running
Shor's algorithm breaks the public-key cryptography today's trust rests on — RSA, Diffie–Hellman and
elliptic-curve signatures. Tentzhen's own chain starts on exactly that: the fab verifier refuses a
computer's TPM quote unless its enrolled key signed it with ECDSA on the NIST P-256 curve
(`firmware/verifier/src/lib.rs`), and the secure-boot keys and the signed policy that will release a
computer's disk are classical public-key cryptography of the same family. So "is our computer actually
safe?" has a precise answer against a future quantum adversary — today, no.

How close is that adversary? QRAM is one marker of how capable this hardware is becoming, and watched
that way this paper is reassuring: the processors that run experiments like it are still at 16 physical
qubits, orders of magnitude below the scale a Shor attack on RSA-2048 is estimated to need — about
twenty million physical qubits by a 2019 estimate (Gidney and Ekerå), under a million by a 2025
re-estimate (Gidney), far above 16 either way. Shor needs no QRAM, so this is a gauge of the substrate,
not a countdown. The threat is a "when", not a "soon" — but the clock still runs: a key enrolled
today could be broken within its service life, and any confidential traffic recorded now could be read
later once the key exchange protecting it falls ("harvest now, decrypt later").

What this demands of us — a post-quantum path for the verifier's signature anchor and the computer's
boot chain — is a security requirement, so it is written where our security is specified
(`fab-security.md`, `riscv-computer.md`), not here. Hashes and symmetric keys are not the worry:
Grover's algorithm only speeds up brute force quadratically, so SHA-256 and a 256-bit AES key keep
enough margin.

## The gap, and what it would take

How far is this from anything Tentzhen could reach? Very. Superconducting QRAM needs
Josephson-junction qubits held near absolute zero in a dilution refrigerator and driven by microwave
control electronics — none of which our Hacker-Fab-class process (NMOS at micron scale, `fab.md`)
leads toward in any planned phase, and none of which is cheap. So the honest grade on "a QRAM we could
build" is `unknown`, and far.

What would have to become true is a long list, and most of it is not ours: a fabrication route for
superconducting devices, cryogenics that don't cost a lab's budget, and control hardware to match. The
near edges — the only places this touches what we do — are two. The **verification** methods are ours
already (`verification.md`): measuring a property and proving a bound is exactly how this site grades a
claim. And **cheap, trustworthy control and measurement electronics** are what the instrument bench is
for (`scope.md`), should it ever be pointed at a cryostat.

The aim the observatory serves is not "build a quantum computer". It is that capability like this
should one day be open, affordable and checkable by ordinary people, not only by the few labs that can
field a dilution fridge. This note marks how far off that is.

## Sources

- Shen et al., "Experimental realization of the bucket-brigade quantum random access memory,"
  [arXiv:2506.16682](https://arxiv.org/abs/2506.16682) (2025), quant-ph. 23 authors; Zhejiang
  University and China Mobile (Suzhou). Submitted 20 June 2025; 10 pages and 5 figures, with a
  13-page, 7-figure supplement. Citation details confirmed against the arXiv abstract page on
  2026-12-04.
- Figures and claims above are the authors'; none is a Tentzhen measurement. Not read here: the
  paper's main-text methods and the supplement's proofs beyond their stated results.
