# Bucket-brigade QRAM on a superconducting processor

A reading note, 2026-12-04, on an outside paper: Shen et al., "Experimental realization of the
bucket-brigade quantum random access memory"
([arXiv:2506.16682](https://arxiv.org/abs/2506.16682), 2025; quant-ph; 23 authors, Zhejiang
University and China Mobile Suzhou). It is not a Tentzhen project; this page records what the paper
reports, for reference. Everything below is the authors' own result, paraphrased from the paper;
the numbers are theirs, measured on their hardware unless a line says the result is from simulation.
This note was written from the paper's abstract and a structured summary, not from an independent
re-run of the experiment, and the main text and the supplement's proofs were not read in full here.

## Overview

The authors build a circuit-based bucket-brigade QRAM end to end on a 16-qubit superconducting
processor, as trees of two and three router layers (4 and 8 addressable data bits). They report
three contributions: a gate decomposition for the routers that cuts circuit depth by more than 30%,
constant-depth teleportation links between layers, and an error-mitigation step that needs no extra
circuits. They then inject errors into single routers and show that the damage stays close to the
branch where it happens — the property the bucket-brigade design was proposed to have. The abstract
describes experimental QRAM as "largely unexplored" before this work; it does not turn on a claim
to be the first, and this note does not make one.

## Why QRAM matters

QRAM (quantum random access memory) lets a quantum computer read classical data at a superposition
of addresses in a time that grows with the logarithm of the memory size:

```
    Σ_i a_i |i>|0>   ->   Σ_i a_i |i>|x_i>
```

given an address register in state Σ_i a_i |i> and a memory holding values x_i. Several proposed
quantum algorithms — in machine learning, quantum chemistry, and search and linear-systems routines
such as Grover and HHL — assume an efficient QRAM exists, and for many of them loading the data is
where the real cost sits. Whether those speedups survive the cost of building and running a QRAM is
one of the open questions the field is weighing; this paper is a step on the hardware side of it.

## How bucket-brigade works

A bucket-brigade QRAM is a binary tree of "quantum routers". A bus qubit enters at the root; each
address bit, taken one layer at a time, tells the routers on the active path which way to send the
bus, so it walks down to one leaf and copies that memory cell's value back up. For a superposition
of addresses the tree is in a superposition of paths at once.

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
the memory size, rather than linearly, because at any moment only the routers on the queried path
are doing much — so the architecture should tolerate noisy routers. That prediction is what the
paper sets out to test on hardware.

## What they built

- **The processor:** 16 transmon qubits on a 2-D square grid. The authors give median gate
  fidelities of about 99.96% for single-qubit gates and about 99.7% for the two-qubit CZ gate, and
  report the two-layer QRAM circuit as 41 CZ layers deep.
- **Cheaper routers.** A QRAM router only ever uses part of the controlled-SWAP (Fredkin) state
  space, so the authors searched for functionally equivalent unitaries that need fewer CZ gates. The
  best router they found uses 10 CZ gates against 16 for the CSWAP-based build, a 37.5% reduction,
  and overall they report more than 30% less CZ depth. Per operation, their router U′ costs 5 or 8
  CZ against the Fredkin's 8 or 10, depending on the qubits' connectivity.
- **Teleportation between layers.** Laying a binary tree flat on a 2-D grid (an "H-tree") would need
  exponentially many ancilla qubits to carry signals between layers, which would break the
  logarithmic-depth promise. The authors use quantum teleportation to link layers in constant depth
  instead, at a measured teleportation fidelity of 0.994 ± 0.005. This used post-selection;
  classical feedforward is not yet implemented.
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

## Limitations

The authors are explicit that this is an early, small demonstration:

- **It is small:** 4 to 8 addressable data bits.
- **The qubit count grows exponentially with the memory size,** which is the standard obstacle for
  bucket-brigade QRAM. The authors propose spreading a QRAM across several chips linked by remote CZ
  gates built from shared Bell pairs, rather than one ever-larger chip.
- **The mitigation does not come free at scale:** discarding runs with any excited router gets
  expensive if applied at every layer, and the supplement analyses applying it only to the first few
  layers, which scales better.
- **The scaling claims past three layers are simulated** (Pauli noise), not measured, and the
  teleportation links relied on post-selection rather than feedforward. So the headline noise-
  resilience-at-scale result is an extrapolation supported by simulation and a proof, not something
  shown on a large device.

## Sources

- Shen et al., "Experimental realization of the bucket-brigade quantum random access memory,"
  [arXiv:2506.16682](https://arxiv.org/abs/2506.16682) (2025), quant-ph. 23 authors; Zhejiang
  University and China Mobile (Suzhou). Submitted 20 June 2025; 10 pages and 5 figures, with a
  13-page, 7-figure supplement. Citation details confirmed against the arXiv abstract page on
  2026-12-04.
- Figures and claims above are the authors'; none is a Tentzhen measurement. Not read here: the
  paper's main text methods and the supplement's proofs beyond their stated results.
