# Observation-conditioned reconstruction experiment

At Pikapro `bd86e0728a719207e564e6a3e05baf08c35d5f27`, arbitrary mid-battle direct reconstruction is not available through its public API. `crates/pikapro/src/battle.rs` defines `Battle` with crate-private state, requests, pending choices, RNG and resolution queue; `Battle::state()` returns an immutable reference, and `Battle::fork()` clones an existing full battle. `Battle::new()` initializes from teams, rather than importing state. A `BattleState` copy alone omits pending choices, the mid-turn queue, RNG and other battle-owned fields. A public tracker also records only observable information: e.g. `pikapro-view/src/side.rs` notes that engine bookkeeping volatiles such as Choice lock are not represented. A general constructor would need a supported upstream import interface, explicit distributions for unobserved state, and checks covering pending effects and phases. Simply writing visible HP and conditions would not establish a valid continuation.

The reconstruction example checks Gen 9 OU team preview. Each proposal
uses the player's registration, independently sampled sets conditioned
on the visible species and gender, and a separate RNG stream. The validator
must accept the teams without normalization and the resulting public
tracker and own request must match. No mid-turn state is imported.

The evaluator alone compares the species prior (4096 teams, seeds
72000–76095) against the actual opponent's registration at 512 fresh
seeds from 163840000. Set identity ignores gender and move order. All
512 single preview proposals matched the observation. The prior contained
3049/3072 true sets, with all six present for 489 teams. Mean inverse
concentration over unique sets was 6.39236 and multiclass Tera Brier score
was 0.45748. These describe the synthetic prior at preview only.

Given true set mass p, three independent draws include it with probability
1−(1−p)³. Grouping identical sets contiguously and taking three equally
spaced points with a single uniform offset gives min(3p,1). Averaged over
the evaluator's true sets, these are 46.73% and 55.84%. The three draws
are dependent. No continuation or posterior calibration follows from
this calculation. The arena uses independent offsets per species, a
fresh fourth attempt and the same full replay checks. It can stop before
three draws. At seed 167116800 against Simple, four blocks of 32 pairs,
guided-strata searched 3324/5479 strategic decisions versus 3322/5470
for guided-seeds. Scores were 182 vs 184 per 256, inconclusive. Extra
preview diversity alone did not resolve later particle loss.

Run `cargo run --offline --locked --example reconstruct` and `cargo test --offline --locked --example reconstruct`. The test accepts the matching synthetic preview and rejects a different roster, a conflicting own registration and a non-preview request. It does not establish observation isolation across hidden sets or continuation equivalence. No performance, calibration or search-strength result is implied.
