# Observation-conditioned reconstruction experiment

Pikapro `bd86e0728a719207e564e6a3e05baf08c35d5f27` exposes no
arbitrary mid-battle constructor. In `crates/pikapro/src/battle.rs`,
`Battle::new()` takes teams and `Battle::fork()` clones a complete
battle. The immutable state view omits pending choices, requests,
the resolution queue and RNG. The public tracker also omits hidden
effects such as Choice lock. A valid continuation needs a supported
import interface, predictions for hidden effects and phase checks.
Never fork the authoritative battle for search.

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
