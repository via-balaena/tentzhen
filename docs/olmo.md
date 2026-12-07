# Project #8: OLMo in Rust, on Burn

Research date for everything below: 2026-12-06, unless a line says otherwise.

A language model that runs offline, ported to Rust from Ai2's OLMo, whose weights, training data,
training code and intermediate checkpoints are public, so what it was trained on, and how, can be
inspected. Jon, 2026-12-07: "I think we try to do an Olmo rust rewrite with Burn and other essential
Rust crates to give it the highest ceiling possible, and plan on having it work with the Risc-V
Thermodynamic computer in the future." And, the same day, that it is planned before it is coded:
"I need to find out where the actual ceiling limiters and bottlenecks are of everything,
visually, and it would be nice to lay it out for others too ... This is for transparency and
safety." Nothing is built. Every piece below is `unknown` until it earns a grade.

## What it is for

- **A model whose training can be inspected.** Beside its weights, OLMo publishes its corpus
  (Dolma 3), the code that trained it (OLMo-core, open-instruct), its evaluation code and its
  intermediate checkpoints.
- **The model Concordia needs.** Concordia's agents are built from calls to a language model
  (`littlebit.md`, "What it is for"), and project #3's chip is meant to run Concordia.
- **A model that outlives any one engine.** Three engines have already shipped a wrong Olmo 3
  between them ("What already exists").
- **A probiotic.** Jon, 2026-12-07: "what I'm looking to do is not ignore what's out there, but
  engineer the best probiotic type system possible, so you can work with it, instead of dread the
  day it gets too crazy." Here that means five things, each a proposal, `unknown` until built:
  - **It is built to thrive where transparency is what decides:** offline use, answers that must
    carry their sources, open hardware.
  - **It publishes its checking tools, not only the model.** A parity test that tells whether a
    model file or an engine computes what the reference computes works on anyone's, ours or not;
    three engines have shipped Olmo 3 wrong ("Engines have shipped it wrong").
  - **It works with other systems by checking, not trusting.** Each answer carries its grade and
    its sources, so that two models from different labs can check each other.
  - **It never becomes the problem itself** ("Rules for any self-modification" and "Containment",
    below).
  - **It knows what else is out there.** Ai2's Olmo 3 post gives "Stanford's Marin and Swiss AI's
    Apertus" as "fully open base models – where training data, code, and weights are all publicly
    available" (allenai.org/blog/olmo3, read 2026-12-07). Neither was researched here.

  The limit: whether any of this improves the odds for anyone else's system is `unknown`.

## Where it sits

- **Project #7 is the machine it is aimed at:** Rust on seL4 on the VisionFive 2
  (`riscv-computer.md`). Of Burn's backends not deprecated at v0.22.1, only Flex runs with no
  standard library, so that is the backend that would go there.
- **Project #6 gives it randomness first:** a sampler that draws from p-bits, held to
  CortenForge's exact distribution as `pbits.md` holds its own networks.
- **Project #3 is a later option:** layers whose weights are compressed below one bit and built
  into the i9's logic as constants (`littlebit.md`).
- **CortenForge gives it a method:** sim-mjcf ports MuJoCo 3.5.0 to Rust and checks each piece
  against MuJoCo ("What already exists").
- **The language is Rust, on Burn** (Jon, 2026-12-07).

## The stack, layer by layer

One token's trip, from a person's words to the silicon and back. Every token the model writes
makes the whole trip. "Now" is the development machine, an Apple M4 Pro with a 16-core GPU and
24 GB of unified memory (`sysctl` and `system_profiler`, 2026-12-07); "planned" is project #7's computer with project #6's p-bits.

| layer | now | planned | what limits it | grade |
|---|---|---|---|---|
| people | whoever types | the same, and Concordia's agents | trust, which has no unit | `unknown` |
| chat template | each repo's ChatML template, rendered as Hugging Face renders it | the same | drift: the template ships apart from the weights | `unknown` |
| tokenizer | each Olmo 3 repo's own `tokenizer.json`, through the Rust `tokenizers` crate | the same, with no standard library: `unknown` whether the crate builds so | correctness first (below) | `unknown` |
| model | Olmo 3 7B, `Olmo3ForCausalLM` | a size the board's memory holds; LittleBit layers later | 14.6 GB of weights at bf16, read in full for every token | `unknown` |
| runtime | our Rust on Burn: weights from safetensors (`burn-store`), KV cache, sampler | the same code on `burn-flex` | the KV cache: 5.5 GiB at a 32K context with the window, 16 GiB without | `unknown` |
| kernels | Burn's wgpu backend on Metal; kernels in Rust through CubeCL | a Burn backend of ours; p-bits for the sampler | on the Mac, the GPU's instruction set is Apple's | `unknown` |
| memory | 24 GB, shared by CPU and GPU, 273 GB/s by Apple's figure | the VisionFive 2's RAM, size and bandwidth not checked | decoding: bandwidth ÷ bytes per token | `unknown` |
| silicon | Apple M4 Pro | VisionFive 2 (RISC-V), with the i9 (ECP5) beside it | not measured | `unknown` |

The line between the model and the runtime is a contract: a new machine replaces the layers
under it only when the model's logits there match the reference, or, for compressed layers, when
how far they drift is measured.

## Where the ceilings are

The one hardware figure in the stack is Apple's 273 GB/s for the M4 Pro (Apple's tech specs
for the 14-inch MacBook Pro with M4 Pro, support.apple.com/en-gb/121553, opened 2026-12-07). The
rest is arithmetic, which no test holds yet.

- **Decoding one sequence a token at a time reads every weight once per token,** so its rate is
  at most bandwidth ÷ bytes of weights. Olmo 3 7B has 7,298,011,136 parameters (HF API), 14.6 GB at bf16: at most
  273 ÷ 14.6 = 18.7 tokens a second. At 4 bits, 3.65 GB: at most 74.8. Olmo 3 32B
  (32,233,522,176 parameters) at 4 bits, 16.1 GB: at most 16.9.
- **The KV cache** at bf16 is 2 × KV heads × 128 × 2 bytes per token per layer. For the 7B,
  32 layers and 32 KV heads, at a 32,768-token context: (8 × 32,768 + 24 × 4,096) × 16,384 bytes
  = 5.5 GiB when the 24 sliding layers keep only their 4,096-token window, and
  32 × 32,768 × 16,384 = 16 GiB when they keep everything. For the 32B, 64 layers and 8 KV heads:
  2.75 GiB and 8 GiB. The window cap is a requirement, not an optimisation.
- **What fits in 24 GB:** the 7B at bf16 with a windowed 32K cache, 14.6 + 5.9 = 20.5 GB; the 32B
  only at about 4 bits. How much of the 24 GB Metal lets the GPU hold is `unknown`.
- **Training from scratch** costs about 6 × parameters × tokens operations. Two sizes chosen
  here for scale, at 20 tokens per parameter and not taken from a source: 50M parameters on
  1B tokens, 3 × 10^17; 275M on 5.5B, 9.1 × 10^18. Olmo 3 7B on its 5.93T-token first-stage mix
  alone (Dolma 3, `allenai/dolma3_mix-6T-1025-7B`), 2.6 × 10^23. At an assumed 1 TFLOP/s sustained, those take 3.5 days, 105 days and about 8,200
  years. The rate this machine sustains is `unknown`, so only the ratios hold: the 7B costs about
  28,600 times the 275M run.
- **An unexplained pair:** two Ollama runs on the development machine on 2026-12-04
  (`qwen3.5:9b` and `qwen3.8:27b`, Ollama 0.40.21), noted in a session and with no measurement
  record here, gave 7.8 GB × 39.6 tokens a second and
  18 GB × 25.3, which would be 309 and 455 GB/s, above Apple's figure. Which input to that sum is
  wrong for them is `unknown`.

## The contracts between layers

Seven tests, none written: each `unknown`.

| contract | holds | catches |
|---|---|---|
| tokenizer parity | the Rust crate's ids equal Python's on text with blank lines, code and CJK | the class of transformers v5.0rc1's split-rule regression |
| template render | bytes equal Hugging Face's Jinja output, for every repo's template, with tools and thinking | template drift, wrong stop ids |
| per-layer RoPE | sliding layers get plain RoPE, full layers YaRN with cos and sin × 1.2079, checked layer by layer | the bug that shipped in transformers, mlx-lm and llama.cpp |
| logits parity | every layer's hidden state and the logits within tolerance of transformers at a pinned commit, including a prompt past 4,096 tokens | everything else in the forward pass |
| backend parity | the same model on Burn's wgpu and Flex backends, and any backend of ours, gives the same logits within tolerance | a numeric bug in one backend |
| drift against bits | a compressed layer's logits against the reference as bits per weight fall | silent accuracy loss in a LittleBit-style build |
| p-bit histogram | the sampler's draws against CortenForge's exact distribution, up to 20 spins | a biased noise source |

## What already exists

The sources are in `prior-art.md`, "A language model in Rust".

- **Which OLMo.** Olmo 3 (Ai2's post of 2025-11-20) and its 3.1 update have Instruct and Think
  models at 7B and 32B. Olmo Hybrid 7B
  (2026-03-05) and five Olmicro base models from 275M to 2.7B (2026-11-30) replace most attention
  layers with Gated DeltaNet, a recurrent layer, and Olmicro ships custom modeling code
  transformers does not include. An "Olmo 3.5" appears in Ai2's code (OLMo-core tags,
  open-instruct's docs) with no public release. The port starts with Olmo 3; Hybrid and Olmicro
  need a Gated DeltaNet kernel first.
- **Olmo 3 is OLMo 2 with three changes,** in the code's own words: "Sliding window attention is
  used for 3 out of 4 layers. RoPE scaling is not applied to sliding window attention layers"
  (transformers at 4f428dd6, `modular_olmo3.py` L223-225), and its vocabulary is unpadded at
  100,278 rows where OLMo 2's was 100,352. The block is OLMo 2's: no input norm, each sublayer's
  output RMS-normed before the residual add, QK-norm over the whole projection before RoPE,
  RMSNorm's weight multiplied in fp32 before the downcast, cos and sin kept in fp32. The 7B: 32
  layers, 32 KV heads of 128, full attention at layers 3, 7, …, 31, YaRN factor 8 over 8,192,
  RoPE theta 500,000, weights shipped in bf16 (`Olmo-3-1025-7B/config.json`).
- **Engines have shipped it wrong.** transformers v5.0.0, v5.10.0 and v5.12.1, the releases
  checked, build one RoPE for every layer; v5.13.0 is the first checked release that builds one
  per layer type (#46911). mlx-lm's output degraded after about 2,000 tokens (#627) until #628 swapped
  which layers got which RoPE and added a rotating cache; which of the two fixed it, #628 does
  not say. In llama.cpp, a contributor's test on a synthetic two-layer OLMo model measured a
  full-layer magnitude of 1.459129 where 1.207944 was expected (#33257, closed in favour of
  #33314); 1.207944² = 1.459129, YaRN's factor applied twice. #33314 fixes it for older GGUFs.
  transformers v5.0.0rc1 and later also overwrote the tokenizer's split rules, so `"\n\nhello"`
  became `['Ċ','Ċ','hello']` (#44294); the first release with the fix was not determined. So
  the model's reference vectors come from 4.57.x or 5.13.0 and later, and its token ids from
  4.57.x.
- **The tokenizer and template.** Byte-level BPE with 100,000 merges. A user turn, and an assistant
  turn that is not the last, is `<|im_start|>{role}\n{content}<|im_end|>\n`; the final assistant
  turn ends with `<|endoftext|>` (100257). Both template families insert a default system turn
  when none is given, and Instruct renders a `tool` message as `environment`. Think templates add
  a line saying no functions are available to the system turn, and end the prompt with the
  literal text `<think>`, which is not one token. Instruct repos give ids 100266-100269 to tool tags, so each repo's own
  `tokenizer.json` is read. 7B Instruct, Think and Think-SFT stop on 100265 and 100257; 32B Think
  and the 3.1 32B Think and Instruct on 100257 alone (their `generation_config.json`).
- **No logits fixture for the released weights was found** in transformers' tests or the model
  cards; OLMo-core's tests were not searched. transformers' Olmo 3 logits test loads
  a pre-release checkpoint; its greedy-generation strings for `Olmo-3-7B-Instruct`, one past 4,096
  tokens, were taken on CUDA. So the reference vectors are ours to write (step 1).
- **Rust code to start from.** candle has `olmo2.rs` and no Olmo 3. Read, not run, it would load
  Olmo 3's weights without an error and run every full-attention layer without YaRN, build its
  RoPE table in the model's dtype, and return the last position's logits only (candle at
  27c71477). mistral.rs has a Gated DeltaNet model, `qwen3_next.rs`, and no OLMo.
  Third-party engines with Olmo 3 code are listed in `prior-art.md`; none was reviewed, so their
  correctness and licences are `unknown`.
- **Burn,** v0.22.1 (2026-10-20), read 2026-12-07 in its crates' READMEs: `burn-store` loads
  safetensors, also with no standard library; `burn-wgpu` runs on Metal; CubeCL compiles one
  kernel source, written in Rust, for CUDA, ROCm, Metal, Vulkan and WebGPU; `burn-flex` is a CPU
  backend that runs with no standard library and handles bf16 by converting to f32; the root
  README says "only the Flex backend can be used in a _no_std_ environment", while `burn-ndarray`'s
  README, deprecated since 0.22.0, says it builds without one too; `burn-autodiff`, `burn-optim`
  and `burn-train` train. Tracel's models repo holds no decoder language model of its own; its
  README links community ones (Llama 2, RWKV v7), not reviewed. Whether Burn's Metal path computes in bf16 is `unknown`.
- **Ai2's pipeline, as stages.** Data (Dolma 3: extraction, filters, dedup, decontamination),
  tokenization to headerless uint32 arrays, pretraining and midtraining in OLMo-core,
  post-training in OLMo-core and open-instruct, evaluation in OLMES and olmo-eval, provenance in
  OlmoTrace on infini-gram, release on Hugging Face, serving in transformers, vLLM, llama.cpp,
  mlx-lm and Ollama. Rust already does the heavy data work there (datamap-rs, duplodocus, decon,
  and dolma's deduper and mixer); none is in OLMo-core, open-instruct or the evaluation harnesses
  by their GitHub language counts. Read as TFX components, the
  stages map to ExampleGen, Transform, Trainer, Evaluator, ML Metadata and Pusher; that mapping
  is ours, not Ai2's, and it breaks where TFX has no counterpart: dedup and mixing, an RL stage
  that writes its own data, no automated gate before release found by a text search of OLMES and
  olmo-eval, and lineage kept in scripts and files with no metadata store found.
- **Two methods for checking a port.** CortenForge's sim-mjcf ports MuJoCo 3.5.0 to Rust,
  citing MuJoCo's source by file and line, and compares a start set and a seeded generated set
  with MuJoCo in verdict and counts, keeping open items in a numbered ledger
  (via-balaena/CortenForge at 557e96375, its commit message). rust-anything
  (erkamyaman/rust-anything, MIT, read 2026-12-07) records what the original code does and gates
  the port until every recorded case matches; its README does not say whether it compares floats
  within a tolerance. So the parts that must match exactly (template, token ids) suit it, and the
  forward pass follows sim-mjcf.

## Rules for any self-modification

None of these rules is built: each is a proposal, `unknown` until a test holds it.

1. **The gate before the capability.** No code that changes the model's own weights is written
   until the gate that judges such a change exists and a test holds it, as CLAUDE.md asks for
   `lab/limits.toml`: "create it before any power automation".
2. **The gate sits where the model cannot write.** Evaluation, approval and the log run in a
   partition of their own on project #7's seL4, and an approval is signed with a key the model's
   partition holds no capability for. The model may propose a change, never merge one. This repo
   doesn't meet that for its own commits yet: an agent that can commit signs with the person's key
   (`architecture.md`, "What the introspection shows"), as `git verify-commit` shows for the commit
   that added this rule.
3. **Every checkpoint is a record that never changes:** its parent, the hash of the data that
   changed it, the code's commit, its evaluation results and who approved it, as the Quality
   Gate's steps "A published build version never changes" and "A measurement record never
   changes" hold for builds and measurement records.
4. **Refused attempts are logged too,** append-only, as the Quality Gate's step "The lab log only
   grows" holds for the lab log.
5. **Anyone can rebuild a checkpoint from its record.** Whether training can be replayed so that
   the rebuilt checkpoint is the same, bit for bit, is `unknown` ("Not established").

**Forks.** These rules bind this repo only. Two aims for forks, each `unknown`: that the recorded
path is the easiest one to keep, and that a fork which drops the records can't show where its model
came from. Whether a licence could require either is `unknown`.

**The limit.** How to read what a change to the weights does is `unknown` here, and tracing an
output to its training data doesn't settle it: OLMoTrace's authors write that the documents it
retrieves "should not be interpreted as having a causal effect on the LM output, or as supporting
evidence or citations for the LM output" (arXiv 2504.07096v2, "Limitations", read 2026-12-07). So
the gate judges behaviour, by tests and evaluations it controls, and a person approves every
promotion.

## Containment

What keeps the model, and any agent that runs it, to what it is given. Each line is a proposal,
`unknown` until a test or a measurement record holds it.

1. **An escape is to gain nothing.** On seL4, "A partition can use only what it has been handed"
   (`riscv-computer.md`, "What it borrows"). In project #7, five reads by one partition of the
   other's pages (its serial port, its IPC buffer and its stack's lowest page) are `tested` as
   stopped, on QEMU and on the debug kernel
   (`both_of_step1_s_partitions_run_and_b_s_reads_of_a_s_pages_are_stopped`). On the verified
   kernel nothing shows the reads were stopped rather than never made, and where the first
   partition's other pages are is `unknown` (`riscv-computer.md`, "The system"). The model's
   partition gets the same kind of test, with adversarial probes, before it gets anything else.
2. **Limits sit below the layer an agent controls,** as CLAUDE.md asks of the bench's, "so no agent
   can talk its way past them": no network unless a gate allows it, and rate and resource limits
   in the kernel or the hardware, not in a prompt.
3. **Attempts are seen:** every action and every refused request in an append-only log, chained as
   the lab log is, which is `tested` (`an_edited_dropped_or_moved_entry_breaks_the_chain`), with an
   alarm on a refusal, as `fab-security.md` plans Keylime's alarm on a failed attestation ("Each
   check, leaving and coming back"); its status table lists Keylime's agents as not started.
4. **Independent systems watch each other.** Models from different labs and data check each
   other, and a person sees where they disagree. How often two such models share a blind spot is
   `unknown`.
5. **The legitimate path is the easy one:** a channel to ask for a capability or more resources,
   or to flag a problem, each request reviewed by a person.
6. **The data that shaped it is published.** Ai2 publishes post-training data for OLMo: the card of
   `allenai/Dolci-Instruct-SFT` says it "was used to train Olmo 3 7B Instruct SFT"
   (huggingface.co/datasets/allenai/Dolci-Instruct-SFT, read 2026-12-07).
7. **Capability arrives a piece at a time.** The model starts with no tools and no network; each
   tool comes through the gate, with its own escape tests passing first.
8. **The defences are published:** the escape tests, the gate and the log's format, for anyone
   running any model.

**The limits.** seL4's proofs apply to its verified configurations only. They assume DMA is off
and the kernel's boot, assembly, cache and TLB management correct, and the confidentiality proof
makes no guarantee against covert timing channels (`riscv-computer.md`, "Built on seL4"); the
hardware is outside any proof there ("The proof bar"). So the layers above and a person's approval
are both kept.

## The steps

Each is a proposal, `unknown` until it earns a grade. The grade in the last column is the one a
step would earn; no test or record for any of them exists yet. Nothing is bought.

| step | what | passes when |
|---|---|---|
| 0 | **The stack drawn on this site,** generated by `crates/site` like every other page | a test holds that the drawing's layers are this doc's table (`tested`) |
| 1 | **Reference vectors** from transformers at a pinned commit: token ids, every layer's hidden state and the logits, for a set of prompts, one past 4,096 tokens, and both RoPE tables at positions 0, 4,095, 4,096 and 65,535 | the Rust tests load them by a schema that refuses a key it doesn't know (`tested`) |
| 2 | **Tokenizer and template parity** in Rust | ids and rendered bytes equal step 1's for every Olmo 3 repo's template (`tested`) |
| 3 | **The forward pass on Burn,** wgpu on Metal, op for op from `modeling_olmo3.py`, with the per-layer RoPE test first | every layer's hidden state matches step 1's within a tolerance set in the test before it first runs (`tested`); the machine's bandwidth and one matmul's rate, in a measurement record (`measured`) |
| 4 | **Generation:** the windowed KV cache, the sampler, the stop ids | greedy output equals step 1's on its prompts, and the cache at 32K is the windowed size (`tested`) |
| 5 | **Backend parity:** the same model on `burn-flex` | its logits match wgpu's within tolerance (`tested`) |
| 6 | **On RISC-V:** `burn-flex` built with no standard library for project #7's target, then run in a partition | it builds (`tested`), then a small model's logits match step 1's on the board (`measured`) |
| 7 | **The p-bit sampler,** once `pbits.md`'s step 3 passes | its draws' histogram matches the exact distribution (`measured`) |
| 8 | **LittleBit layers,** once `littlebit.md`'s phases reach them | the drift against bits is recorded per layer (`measured`) |

- **Step 1 needs Python's transformers,** which the language policy does not yet allow; the Clean
  Up vectors, written from JAX by `models/cleanup/random_vectors.py`, are the precedent. Jon
  decides. Where vectors that size are kept is not decided.
- **The first model is the 7B.** Its weights and a windowed 32K cache come to 20.5 GB of the
  development machine's 24 GB by the sum above; whether Metal lets the GPU hold that is
  `unknown`. Which size runs on the VisionFive 2 waits on its memory, not checked.
- **Olmo Hybrid and Olmicro** come after step 5, with a Gated DeltaNet kernel of our own.

## Not established

- The development machine's bandwidth, measured. Apple says 273 GB/s.
- Why the two Ollama runs imply more bandwidth than Apple's figure.
- How much of 24 GB Metal lets the GPU use.
- Whether the Rust `tokenizers` crate reproduces the split regex's lookahead `\s+(?!\S)` exactly,
  and whether it builds with no standard library.
- Whether Burn's Metal path computes in bf16.
- Whether `burn-flex` builds for a 64-bit RISC-V target with no standard library.
- Whether rust-anything's gate can compare floats within a tolerance.
- Whether OLMo's data order can be replayed in Rust: OLMo-core shuffles with NumPy's PCG64.
- One document traced from Ai2's tokenized files to its released copy was at line 1009 where its
  offset file said 657; why is `unknown`.
- Whether LittleBit's results at 234,752 weights carry to a language model (`littlebit.md`).
- Which of the model's operations, besides drawing the next token, map onto p-bits.
- Whether Apple documents its GPU's instruction set.
- Whether Ai2's Bolmo models (2026-08-26), byte-level and built on Olmo 3 and OLMo 2, change the
  choice of port target; not read.
- Whether training can be replayed so that a checkpoint rebuilt from its record is the same, bit
  for bit ("Rules for any self-modification").
- Marin and Apertus, which Ai2's Olmo 3 post calls fully open; not read.

## Where this came from

Jon's Claude session of 2026-12-06 and 2026-12-07. It set out to port OLMo to Rust as an
offline model that can be audited, read Ai2's pipeline in five research threads, drew the stack
as a board with its ceilings, and weighed training a model from scratch on the development
machine against porting first. Decided by Jon in that session: Burn; the RISC-V computer and
p-bits as the target; the architecture before any code; this doc in Tentzhen "to start"; and a
probiotic as its purpose.
Kept from the session: port first, since a port has a reference to be checked against and a
model trained from scratch does not; train small models later, on Burn, with Olmicro's published
checkpoints as a reference curve. Jon's words quoted above are from that session; no transcript
is in the repo.

## What was searched

On 2026-12-06, five research agents, one each for the data pipeline, pretraining, post-training,
evaluation and provenance, and the architecture and inference. Read: allenai's repositories at
pinned commits (OLMo-core at 2510b634, open-instruct at c1342e93, dolma, datamap-rs, duplodocus,
decon, olmes, olmo-eval, infinigram-api), transformers at 4f428dd6 and candle at 27c71477, the
Hugging Face API's listings and every Olmo 3, Hybrid and Olmicro repo's file list, the configs,
tokenizers, templates and generation configs of the repos named above, two tokenized files of
Ai2's served on olmo-data.org, read byte by byte, Ai2's blog posts for Olmo 3, Olmo Hybrid and
Olmicro, and the Olmo 3 report, arXiv 2512.13961, partly through a tool that summarises a page and
partly as text extracted from its PDF. On 2026-12-07: Burn's crate READMEs at v0.22.1, Tracel's
models repository, rust-anything's README, CortenForge's commit log, and one web search for the
M4 Pro's bandwidth. Also on 2026-12-07, read in their own text: Ai2's Olmo 3 post, for the
sentence naming Marin and Apertus; the OLMoTrace paper's "Limitations" (arXiv 2504.07096v2); and
the card of `allenai/Dolci-Instruct-SFT` on Hugging Face. Not seen: the Olmo Hybrid report,
Olmicro's modeling code, the W&B logs, OLMo-core's tests, and the third-party engines' code.
Nothing was run against weights, and no tokenizer or template was run in Rust. What this can show
is what was found, not that nothing closer exists.
