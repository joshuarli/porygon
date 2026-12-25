# Roadmap

This is the single plan for this repository: all current and future work, and the handoff for resuming it. Campaigns are sections below, and their items interleave in **Sequence**. "Resume the roadmap" means continue from **Status**.

## Status

**idle 2026-12-23**. The [Unified AI plan](#unified-ai-plan) is complete: `ace` is the default opponent of Porygon Play in both games. It passed every Must on its first qualification attempt for about 20.7 of 40 CPU-hours. Of its stretch goals, 5% of the CPU passed, parity with unrestricted `mastermind` passed in singles only, and Foul Play at its default search beat it. No paid compute. At most four workers across all lanes on the owner's Mac.

- **First command** on resume is `git fetch origin 'refs/heads/park/*:refs/remotes/origin/park/*' 'refs/heads/feat/play-default:refs/remotes/origin/feat/play-default' 'refs/heads/feat/unified-ai:refs/remotes/origin/feat/unified-ai'`.
- **Next slice of Porygon Play** is step 1 of [Successor of ace](#successor-of-ace). The collector and the trainer are ready, and no games of the experiment are played yet. On 2026-12-23 the owner chose not to start it, so ask before spending its 4 CPU-hours. Its commands are under the steps.
- `mastermind` will not become the default. `feat/play-default` at `ea73a42` is kept for its reviews of finished battles. See [Porygon Play](#porygon-play).
- `park/20261223-play-learn` at `df9e49b` holds the self-play tapes and networks. Never merge it. Its `play/learn-data/README.md` says who played each tape and which games no commit can repeat. Note: tape `1500000.tape` holds 50,000 `gen9randombattle` games played by `tactician`, and the remaining 14 tapes hold 327,000 `gen9randomdoublesbattle` games.
- `park/20261223-play-lab` at `7462d8c` holds the earlier search knobs. Never merge it. Delete it after item 4 of [Compute efficiency](#compute-efficiency).
- **Next campaign slice** is [Sequence](#sequence) item 1. Use the `56b2839` probe with the [full-prior panels](random-battle.md#full-prior-coverage-result) on main. Reproduce 1482 versus 907 unseen targets, then measure retained replies and visits on the same requests before fresh matched games.
- Silver passed. The fitted policy scored 57.40% against v11. Gold transfer and the 55% test remain open. [Narrow missed validation](paired-search.md#narrow-validation-result), so keep its conditional transfers closed. [Both direct cost checks](paired-search.md#direct-policy-cost-checks) passed. The marginal and Depth scoring windows are untouched. Keep six and eleven batches respectively.

Four incomplete attempts stopped at block boundaries during winddown. Resume only missing indices under the frozen budgets and order on the shared M5 Max. Withhold scores until each full verifier passes.
- `park/20261222-tera` at `ece1fca` holds 75/128 training and 9/32 diagnostic blocks. Use `875a914` and the [Tera procedure](paired-search.md#what-spending-tera-changes) before fitting.
- `park/20261222-tuning` at `67cec84` holds 176/256 paired training blocks. Use `e4e09db` to finish [paired policy shifts](paired-search.md#replaying-the-paired-policy-shifts) before fitting.
- `park/20261222-completion` at `c929cd0` holds 441/768 blocks. Use `3762ead` and [six batches](challenger.md#playing-the-four-controllers) to complete and verify 054–821.
- `park/20261222-endurance` at `5483281` holds 144/384 blocks per panel with 18432 native replays. Use `569273a`, the `bdf4ee6` [500 ms schedule](challenger.md#fresh-55-test-with-a-500-ms-ceiling), original clocks and full Showdown checks.

For each lane set `lane` to its name after the date and `dir` to an empty directory. Run `git archive "origin/park/20261222-$lane:probes/search/evidence/paused/$lane" | tar -xf - -C "$dir"`, then in that directory run `shasum -a256 -c SHA256SUMS && (for f in *.tar.gz; do tar -xzf "$f" || exit 1; done)`. Rebuild the [staged probe](paired-search.md#evaluation-inside-the-tree) from the recorded revision.

The unrelated local `repomod/fix/3167c9895db4bbdbf8c7978bb6a2f41a` at `d7f1c67` predates this campaign. Leave it to its toolchain owner.

## Compute efficiency

The aim is strength per CPU-second and knowledge per CPU-hour, not a stronger opponent at any price.
The first goal is a student that holds its own against unrestricted `strategist` in Random Doubles at one
tenth of its CPU. Larger networks, deeper searches, more games and busier cores are not progress by themselves.

What the records and the code already say. CPU is per decision on the M5 Max:

| Fact | Value | Source |
| --- | ---: | --- |
| `strategist` against `tactician`, no limit | 114 and 32 ms | receipts, seeds 9111 and 9112 |
| The same with a 50 ms limit, where `strategist` scored 0.647 | 38 and 30 ms | receipt, seed 9115 |
| `mastermind` against `strategist`, no limit | 164 and 134 ms | receipts on `feat/play-default`, seeds 9130 and 9131 |
| Decisions per player and game | 16 | the same receipts |
| 500 pairs of `strategist` against `tactician` | 0.7 CPU-hours | the same receipts |
| 100000 self-play games with a network, reduced search | about 9 CPU-hours | profile, 100 games |
| One network from 200000 games, reading the tapes included | about 0.1 CPU-hours | file times, 12 workers |
| Reading 25000 games from a tape, features included | 10 CPU-seconds | profile |

Where one worker's CPU goes, sampled every millisecond on a busy host. Shares are of all CPU spent choosing:

| Part | `strategist` | Reduced search of self-play | `tactician` |
| --- | ---: | ---: | ---: |
| Imagining the foe, both searches | 92% | 64% | 54% |
| Comparing its own actions | 8% | 36% | 46% |
| Damage and speed of the active Pokémon, `Threats::new` | 34% | 31% | 62% |
| The network | 34% | 34% | none |
| The simple turn | 14% | 13% | 25% |
| The rest of reading a position | 12% | 11% | 5% |
| One-on-one damage, `Matchups::new` | 2% | 6% | none |
| Drawing worlds | 1% | 1% | 3% |

The first two rows split the whole one way and the others split it another way, with small parts left out.

- Self-play is the largest cost. Reading tapes again and training are small, so a feature cache is not worth
  building.
- An unrestricted `strategist` choice of moves rates about 53000 positions to imagine the foe and at most 3600 to
  compare its own actions, counted over 628 choices. Each of 120 imagined battles runs two searches of about 220
  ratings. A rating costs about 2.8 µs. The foe's reply is therefore the first thing to distill, before the
  planner's own policy.
- Without both imagined searches a choice would cost about 10 ms, one twelfth of today. That leaves a reply
  policy about 2 ms per choice before the student misses one tenth of the CPU, unless its own comparison gets
  cheaper too.
- A network that replaces the ratings must be consistent: random error of 0.03 per action pair cut the score to
  0.379. In singles a [learned shortlist](paired-search.md#player-shortlist-result) kept 97.69% of final
  actions and gained nothing at matched CPU. Pruning alone is not a result until matches show it.

Work in this order:

1. [x] Keep the 377000 self-play games and 15 networks on `park/20261223-play-learn`. To use them, check that branch out and run
   `play/learn-data/restore.sh DIR`, then set `PLAY_LEARN` to `DIR`.
2. [x] Profile one worker. The result is above.
3. [x] Draw the frontier with less search and no learning. The result is [below](#the-line-without-learning).
4. [ ] Teach a small policy the foe's reply. `ace` is already the cheap agent: it meets every target below without a
   policy, by [qualification](#qualification-attempt-1). So the policy has to beat `ace` at the same CPU rather than equal
   `strategist`. The labels are the replies that `strategist` already searches for. Split them by game. Use the policy in place of both imagined
   searches, then only where it is unsure.
5. [ ] Teach a ranking of the planner's own joint actions the same way, and spend battles where the ranking and
   the search disagree or the best two are close.
6. [ ] Optimize what the profile names, if the student still needs it: first `Threats::new`, then the network by
   rating all actions of one battle in a batch, updating the first layer only for Pokémon that changed, or
   quantizing. Keeping the `Sheet` of a repeated imagined battle could save about 1% and is not worth doing.
7. [ ] Use `ace` for self-play, by [Successor of ace](#successor-of-ace). Spend unrestricted search on labels, hard
   positions and final matches.

The student is done when all of these hold in Random Doubles:

| Measure | Target |
| --- | ---: |
| CPU per decision, mean, against unrestricted `strategist` in the same match | at most one tenth |
| Score against unrestricted `strategist`, lower bound over 1000 pairs, on two fresh seeds | above 0.45 |
| Decision time, p95, M5 Max | under 10 ms |
| Policy inference | under 1 ms |
| Score against `heuristic` and `tactician` | no worse than `strategist` |

### The line without learning

`strategist` with less search against unrestricted `strategist` in Random Doubles. CPU is the variant's share of
its opponent's mean CPU per decision in the same match. The first table is the line, from fresh battles on seed
9302 with 192 pairs each:

| Variant | CPU | Score | 95% interval |
| --- | ---: | ---: | --- |
| 56 imagined foes instead of 120 | 51% | 0.505 | 0.447 to 0.564 |
| 24 imagined foes | 26% | 0.495 | 0.423 to 0.566 |
| Reduced search of self-play | 9%, 10.6 ms | 0.469 | 0.397 to 0.541 |

The screens that chose them, all on the same 128 pairs of seed 9301. The three chosen scores lean high because they
were picked for being high:

| Variant | CPU | Score | 95% interval |
| --- | ---: | ---: | --- |
| 56 imagined foes | 51% | 0.578 | 0.499 to 0.659 |
| 120 imagined foes, about half the battles in each | 52% | 0.469 | 0.388 to 0.549 |
| 24 imagined foes | 26% | 0.547 | 0.464 to 0.631 |
| 56 imagined foes, short searches | 24% | 0.484 | 0.407 to 0.561 |
| Reduced search of self-play | 9% | 0.508 | 0.416 to 0.599 |
| 12 imagined foes, short searches | 11% | 0.492 | 0.397 to 0.587 |
| No searching foe | 7% | 0.340 | 0.254 to 0.426 |

- No loss shows at one half or one quarter of the CPU. A loss of up to about 0.05 at one half and 0.08 at one
  quarter is still possible.
- At 9% the reduced search is close to `strategist`, but its lower bound of 0.397 misses the target of 0.45.
- Some search for the foe's reply is needed. Without any, the score drops to 0.340. A few short searches recover
  most of it, so the other nine tenths of the CPU buy little that these matches can measure.
- `tactician` scored 0.31 to 0.34 at about 28% of the CPU, far below this line.

Every variant keeps the network and the three searching foes in four battles. Settings are `KEEP`x`BATTLES` a
round. Own rounds are `all`x6, 48x18, 16x50, 6x125 and foe rounds `all`x5, 12x8, 4x16 as in `strategist`, except: half
the battles has foe rounds `all`x2, 12x4, 4x8; short searches have `all`x2, 8x4, 3x8; the reduced search has the
short searches, 18 foes and own rounds `all`x6, 24x10, 8x16, 3x24. The pair results are in `play/evidence/frontier`,
named by these settings. The seven screens took 1.22 CPU-hours and the three matches 0.80, of 2.5 allowed.

Rules for every experiment here:

- Development uses recorded positions. A first screen plays 32 to 128 pairs. At 128 pairs the 95% interval is
  about 0.09 either way, so it can reject a bad candidate but never show parity. Survivors go on in
  blocks under a stopping rule written down first. The promotion rules of [Porygon Play](#porygon-play) do not change.
- Write the CPU-hour budget down before a run and the CPU spent after it. A screen gets 0.5 CPU-hours. Anything
  above 5 needs a result from a cheaper step that justifies it.
- Use at most four workers in total on the owner's Mac, across all lanes. `PLAY_LEARN_THREADS` and
  `PLAY_STRENGTH_THREADS` default to 4 for one run, so set them lower when lanes run side by side. A larger
  value is a deliberate choice for a fleet host.
- Report score against measured CPU at several budgets. Keep every agent that no cheaper agent matches. A stronger
  agent that costs more joins that list and does not replace the others.

### Unified AI plan

This supersedes the ordering and target of item 4 above for the current campaign:

- **Scope.** One agent ID, one planner code path, one set of weights for `gen9randombattle` and `gen9randomdoublesbattle` (battle type may be read as an input; no separate network or agent per format). Out of scope: OU/built-team formats, Grandmaster campaign and `park/20261222-*`, web UI, online play.
- **Must (both formats):**
  1. Mean process CPU/decision <= 10% of unrestricted `strategist` in the same match.
  2. Beats unrestricted `strategist`: 95% pair lower bound > 0.50 on two fresh 1000-pair seeds (fallback: > 0.45 reported as parity within 0.05).
  3. No worse than `strategist` vs `heuristic`, `tactician`, `foresight` (and in doubles `poke-env`, `showdown-brain`), 500 pairs each on same seeds, paired diff 95% lower bound > -0.05.
  4. p95 decision time < 10 ms on quiet M5 Max; peak RSS <= `strategist`.
  5. Unified, native Rust, no Python/Node at run time; determinism, legality, hidden-info isolation, `make play-check`, macOS arm64 + both Linux musl targets pass.
- **Stretch (in order):**
  6. <= 5% of `strategist` CPU with Must 2 still passing.
  7. 95% lower bound > 0.45 vs unrestricted `mastermind` on two fresh 1000-pair seeds in both formats.
  8. Independent strong singles opponent: check offline Foul Play on `gen9randombattle` at matched CPU.
- **Budget & stopping rules.** Total 40 CPU-hours (max 4 workers). Reserve 12 CPU-hours for qualification (revise after measuring cost). Screens <= 128 pairs and <= 0.5 CPU-hours; anything > 5 CPU-hours requires a cheaper justifying result. Screens reject candidates and never prove parity; drop an idea after two failed screens unless a measurement explains the failure. Never tune on qualification seeds; max 3 qualification attempts on fresh seeds. Compare CPU only on a busy host; measure p95 only on a quiet host.
- **Order of work:**
  - A. Worktree `.work/wt/unified` on `feat/unified-ai`; internal `Effort::parse` + `trial_` entrants; keep `strategist` untouched; update roadmap and push. (Spend so far: 0.00 CPU-h.)
  - B. Measure singles baseline CPU; screen `mastermind` network + position reading (`mm` and `mm0`) and reduced `strategist` at ~10% and ~5% CPU in both formats (128 pairs each, seed 9401). Replaces the 1000-pair reduced-`strategist` test as the next step.
  - C. Profile best candidate; remove repeated work in `sheet()`/`Matchups::new`, `Threats::new`, incremental state updates, batched evaluation. Exact changes must match recorded choices/seeds; approximate ones need matches.
  - D. Train one unified network on singles and doubles tapes together with per-format held-out sets (use existing `1500000.tape` + doubles tapes first; collect more singles games starting with 25,000 only if screens show a gap). Judge by matches, not loss.
  - E. If CPU or strength still falls short, distill a small reply policy split by game (replace imagined search, then uncertainty-gated), then own joint-action ranking.
  - F. Freeze best candidate, qualify on fresh seeds, assign its own ID, keep older opponents selectable and unchanged, set default, update docs/platform/qualification records, merge.

| Step | Run | Budget (CPU-h) | Spent (CPU-h) | Result |
| --- | --- | ---: | ---: | --- |
| A | Setup, `Effort::parse`, `trial_` harness, identity check (4 pairs, seed 9300) | 0.05 | 0.01 | pass (`[0,0,4,0,0]`, 157.16 vs 157.92 ms CPU) |
| A | Singles baseline `strategist:tactician` (32 pairs, seed 9400) | 0.10 | 0.05 | `strategist` 70.56 ms CPU (32 dec/player/game), `tactician` 8.72 ms, 0.531 [0.351, 0.708] |
| B1 | Doubles screens, 128 pairs each, seed 9401, R10 = `18_allx6.24x10.8x16.3x24_allx2.8x4.3x8`, R5 = `9_allx4.16x6.6x10.3x16_allx2.6x2.3x4` | 0.8 | 0.76 | four rows below |
| B1 | `st` R10 | | | 8.6% CPU (12.30 ms), 0.496 [0.412, 0.580] |
| B1 | `mm` R10 | | | 13.5% CPU (18.52 ms), 0.648 [0.561, 0.735] |
| B1 | `mm0` R10 (no look at the next turn) | | | 9.2% CPU (12.94 ms), 0.645 [0.552, 0.735] |
| B1 | `mm` R5 | | | 6.4% CPU (8.97 ms), 0.648 [0.551, 0.742] |
| B2 | Singles screens, 128 pairs each, seed 9401 | 0.7 | 0.51 | three rows below |
| B2 | `st` R10 | | | 8.0% CPU (5.62 ms), 0.504 [0.420, 0.588] |
| B2 | `mm` R10 | | | 10.7% CPU (6.84 ms), 0.645 [0.560, 0.729] |
| B2 | `mm` R5 | | | 4.2% CPU (2.78 ms), 0.594 [0.504, 0.683] |

Qualification cost estimate from measured CPU: ~2.0-2.8 CPU-h per 1000-pair doubles seed vs `strategist`, ~1.25 CPU-h per 1000-pair singles seed vs `strategist` (~7.5 CPU-h for Must 2 on both formats × 2 seeds). Must 3 candidate runs on existing `strategist` seeds (9113, 9114, 8001) add ~1.5-2 CPU-h (more if re-running `strategist`). Keeping the 12 CPU-h reserve.

In doubles the new network and position reading carry the gain, and most of the search can go: 6% of the CPU scored the
same as 13%. These screens cannot rank the three `mm` settings.

In singles the same network and position reading win too, so step D has no gap to close and waits. `mm` R5 is the
candidate: it is the cheapest setting that led `strategist` in both screens. Step C comes next because the p95 limit
of 10 ms is the furthest from passing: `mm` R5 in doubles had a p95 of 24.5 ms on a busy host. An exact speed-up helps
`strategist` as well, so it lowers the time and not the share of CPU.

### Results of step C

Names: `mm` is the network and stricter rules of `mastermind`, `mm0` the same without its look at the next turn, and
`late` looks at the next turn only for actions that pass the first round. L6, L9, L12 and LX are efforts:

- L6 = `late_mm_6_allx2.24x4.10x8.3x16_allx2.6x2.3x4`
- L9 = `late_mm_9_allx2.40x4.12x10.3x20_allx2.6x2.3x4`
- L12 = `late_mm_12_allx2.24x6.10x12.4x24_allx1.6x2.3x4`
- LX = `late_mm_18_allx4.40x8.12x20.4x40_allx2.8x3.3x6`

Screens against `strategist`, 128 pairs each:

| Setting, seed | Doubles CPU | Doubles score | Singles CPU | Singles score |
| --- | ---: | --- | ---: | --- |
| `mm0` R5, 9401 | 3.9% | 0.645 [0.554, 0.733] | 3.2% | 0.543 [0.453, 0.633] |
| L9, 9402 | 4.5% | 0.613 [0.521, 0.704] | 4.0% | 0.578 [0.484, 0.671] |
| L12, 9402 | 4.6% | 0.660 [0.567, 0.750] | 4.7% | 0.543 [0.461, 0.626] |

Those cannot rank close settings, so each variant then played L9 directly over 1000 pairs from seed 9501. The score is the
variant's. L9 took about 5.2 ms of CPU a choice in doubles and 2.1 ms in singles. The host was busy, so p95 is high.

| Variant | Doubles score | Doubles CPU, p95 | Singles score | Singles CPU |
| --- | --- | ---: | --- | ---: |
| `mm` R5, looks ahead in every round | 0.491 [0.460, 0.523] | 7.4 ms, 19.1 ms | 0.514 [0.489, 0.539] | 2.1 ms |
| L6 | 0.483 [0.450, 0.517] | 3.7 ms, 7.5 ms | 0.482 [0.448, 0.516] | 1.5 ms |
| L12 | 0.500 [0.465, 0.536] | 5.2 ms, 9.9 ms | 0.547 [0.512, 0.582] | 2.4 ms |
| LX | 0.550 [0.516, 0.585] | 12.2 ms, 24.0 ms | 0.524 [0.491, 0.559] | 5.3 ms |
| L9 with trust 50% | 0.493 [0.461, 0.525] | | 0.494 [0.462, 0.526] | |
| L9 with trust 20% | 0.474 [0.441, 0.506] | | 0.509 [0.476, 0.543] | |

- Looking ahead late halves p95 in doubles and shows no loss.
- L12 is frozen as `ace`. It leads L9 in singles at nearly the same CPU. LX gains in doubles, but its p95 rules it out.
- Exact changes in `fa00aac` cut cycles per choice by 12% in doubles and 19% in singles. `strategist` shares them.
- Failed: remembering the best damage per imagined battle. Choices stayed identical, but instructions fell 1% in doubles
  and rose 7% in singles. It was removed.
- Steps D and E were not needed. No screen showed a singles gap for them to close.

Steps A to C took 3.7 CPU-hours, 3.52 of them in the receipts of `play/evidence/unified`.

### Qualification attempt 1

Fixed before any of it was played. `ace` does not change during an attempt.

| Part | Match | Seeds, pairs | Budget (CPU-h) |
| --- | --- | --- | ---: |
| Must 1 and 2 | `ace:strategist`, both formats | 9811 and 9812, 1000 each | 4.5 |
| Must 3 | `ace` and `strategist` against `heuristic`, `tactician`, `foresight`, both formats | 9821, 500 each | 4.0 |
| Must 3 | `ace` and `strategist` against `poke-env`, `showdown-brain`, doubles | 9821, 500 each | 2.0 |
| Stretch 7 | `ace:mastermind`, both formats, only if Must 2 passes | 9831 and 9832, 1000 each | 5.5 |

```sh
cd play
PLAY_STRENGTH_THREADS=2 PLAY_STRENGTH_PAIRS=1000 PLAY_STRENGTH_SEED=9811 PLAY_STRENGTH_MATCHES=ace:strategist \
  PLAY_STRENGTH_FORMAT=gen9randomdoublesbattle PLAY_STRENGTH_RECEIPTS=DIR \
  cargo test --release --test strength opponents_by_strength -- --ignored --nocapture
```

Must 1 and Must 2 passed on both seeds in both formats. So did the 5% stretch goal. The host was busy, so these p95 are
not the quiet measurement that Must 4 asks for. The four matches took 4.63 CPU-hours.

| Format, seed | Score of `ace` | CPU a choice, `ace` and `strategist` | Share | p95 of `ace` |
| --- | --- | ---: | ---: | ---: |
| Random Doubles, 9811 | 0.651 [0.617, 0.687] | 5.32 ms, 116.15 ms | 4.6% | 10.6 ms |
| Random Doubles, 9812 | 0.643 [0.609, 0.678] | 5.82 ms, 127.36 ms | 4.6% | 11.6 ms |
| Random Battle, 9811 | 0.609 [0.573, 0.644] | 2.43 ms, 50.96 ms | 4.8% | 3.8 ms |
| Random Battle, 9812 | 0.593 [0.556, 0.629] | 2.69 ms, 56.84 ms | 4.7% | 4.2 ms |

Must 3 passed in both formats. Each row plays the same 500 pairs from seed 9821 with both agents, and the difference
is `ace` minus `strategist`. Its lower bound has to be above -0.05. The 16 matches took 5.41 CPU-hours of 6.0.

| Format, opponent | `ace` | `strategist` | Difference | CPU a choice, `ace` and `strategist` |
| --- | ---: | ---: | --- | ---: |
| Random Doubles, `heuristic` | 0.926 | 0.919 | +0.007 [-0.014, +0.028] | 5.61 ms, 125.39 ms |
| Random Doubles, `tactician` | 0.758 | 0.648 | +0.110 [+0.072, +0.148] | 5.57 ms, 118.95 ms |
| Random Doubles, `foresight` | 0.785 | 0.751 | +0.034 [-0.001, +0.069] | 5.75 ms, 117.92 ms |
| Random Doubles, `poke-env` | 0.927 | 0.930 | -0.003 [-0.024, +0.018] | 5.74 ms, 128.50 ms |
| Random Doubles, `showdown-brain` | 0.978 | 0.977 | +0.001 [-0.012, +0.014] | 6.30 ms, 149.73 ms |
| Random Battle, `heuristic` | 0.807 | 0.770 | +0.037 [+0.005, +0.069] | 2.66 ms, 54.82 ms |
| Random Battle, `tactician` | 0.619 | 0.591 | +0.028 [-0.011, +0.067] | 2.67 ms, 54.10 ms |
| Random Battle, `foresight` | 0.802 | 0.787 | +0.015 [-0.018, +0.048] | 2.60 ms, 56.58 ms |

Must 4 passes. The p95 test was fixed before it ran: `ace:heuristic` in each format, 50 pairs from seed 9851, one game at
a time, until three runs had `perf-gate-ready` pass before and `perf-gate-ready -1` after. The slowest p95 was 8.02 ms in
Random Doubles and 2.73 ms in Random Battle. Six more runs did not count because other work began during them:
five in doubles, with a p95 of 7.98 to 8.16 ms, and one in singles with 2.72 ms. Peak memory over 8 pairs against `heuristic`, one game at a time, was 11.6 to
12.0 MiB for `ace` and 13.4 to 14.0 MiB for `strategist`, in both formats.

Must 5 passes with `ace` as the default opponent: `make play-check` on macOS, and the test suite of both musl
targets in Alpine 3.23 without a network (x86_64 ran under emulation on the Mac). Eight pairs of `ace:heuristic` from seed
9500 in each format gave the same choices, move for move, on all three targets.

Stretch 7 passed in Random Battle and failed in Random Doubles. The lower bound of `ace` against unrestricted
`mastermind` has to be above 0.45 on both seeds. Doubles missed it on the first, so its second seed was stopped after
about 0.4 CPU-hours: it could no longer change the result. The three finished matches took 4.43 CPU-hours of 5.5.

| Format, seed | Score of `ace` | CPU a choice, `ace` and `mastermind` | Share | Result |
| --- | --- | ---: | ---: | --- |
| Random Battle, 9831 | 0.504 [0.469, 0.540] | 2.51 ms, 66.53 ms | 3.8% | pass |
| Random Battle, 9832 | 0.522 [0.488, 0.556] | 2.52 ms, 66.58 ms | 3.8% | pass |
| Random Doubles, 9831 | 0.469 [0.434, 0.505] | 5.57 ms, 147.97 ms | 3.8% | fail |
| Random Doubles, 9832 | stopped | | | not played out |

### Stretch 8: Foul Play in Random Battle

The pinned offline Foul Play can play `gen9randombattle` through `tools/foul_play_rival.py`. It normally downloads its
set statistics. The adapter gives it 100,000 teams of this repository's own generator instead, so no outside data is
used. `foul-play-MS` searches each of its two to four imagined battles for MS milliseconds, half that early on. Its
default is 100. In a smoke test of 72 games it made no refused choice. Its own Python costs about 27 ms a choice before any
search, so it cannot play at the CPU of `ace`. Fixed before play, all from seed 9841:

| Match | Pairs | Question | Budget (CPU-h) |
| --- | ---: | --- | ---: |
| `ace:foul-play-1` | 500 | The least CPU it can use | 0.4 |
| `mastermind:foul-play-20` | 250 | The same network and code as `ace` at about equal CPU | 0.7 |
| `ace:foul-play-100` | 250 | Its default search | 1.4 |

They took 2.05 CPU-hours of 2.5, without a refused choice.

| Match | Score of the first | CPU a choice, first and second |
| --- | --- | ---: |
| `ace:foul-play-1` | 0.517 [0.467, 0.567] | 2.57 ms, 29.76 ms |
| `mastermind:foul-play-20` | 0.348 [0.281, 0.415] | 72.05 ms, 64.81 ms |
| `ace:foul-play-100` | 0.324 [0.261, 0.386] | 2.18 ms, 232.21 ms |

`ace` holds level with Foul Play that spends 12 times its CPU, nearly all of it Python, and loses to its default search.
At about equal CPU Foul Play is clearly stronger than `mastermind`. The likely reason, untested, is that it looks many
turns ahead where `mastermind` imagines more battles. Foul Play knew the set statistics of the generator, as `ace` does. Its search
is timed, so these games do not repeat exactly.

### Successor of ace

The aim is a network that beats `ace` with the search of `ace`, so at the same CPU. The ceiling is 40 CPU-hours for
all steps, and it is not a target. The [experiment rules](#the-line-without-learning) apply.

Until this section was written, the tools on `main` could not do this. `collect` and `screen` played every network as
`strategist`, reduced by default. `train` read positions without the stricter rules, so a network would have learned other meanings for its
inputs than `ace` gives them. Both now follow `ace`, and the [Play guide](play.md#opponents) has the commands.

CPU to play one self-play game with the network of `ace`, over 200 games on a busy host. Each row had its own teams:

| Player, `PLAY_LEARN_NET` | Random Doubles | Random Battle |
| --- | ---: | ---: |
| `ace` | 0.20 s | 0.17 s |
| `ace@mastermind`, how `feat/play-default` played the last tapes | 0.66 s | 0.37 s |
| `ace@strategist`, what `main` played before | 0.30 s | 0.24 s |

1. [ ] Find which player's games teach more for the same CPU, in Random Doubles. Budget: 4 CPU-hours.
   - Give `ace` and `ace@mastermind` one CPU-hour each: about 17500 and 5500 games. Do not use `ace@strategist`: its
     rules do not match the network, so losing would show nothing.
   - Train six networks on each whole tape and six on its first half, from starts 1 to 6, with `ace` as the only teacher
     and no older tapes. Older tapes would hide the difference.
   - Every network plays `ace` over the same 500 pairs. Compare the six scores of each side, with the network as the
     unit. The halves give the learning curve.
   - If the 95% interval of the difference includes zero, use `ace`.
2. [ ] Train the successor on the 325000 games behind `ace` plus at most 3 CPU-hours of new ones. Choose among six starts on
   one seed. It replaces `ace` if it beats it over 1000 pairs on each of two fresh seeds, in both formats, with the lower
   bound above 0.50 and no more CPU per decision. If more games did not help in step 1, stop and look at the inputs
   of the network instead.
3. [ ] Train on both formats together. `train` reads one format per run, so a tape first has to carry its own. Compare with
   a network that saw the same number of doubles games only, in both formats.
4. [ ] Find out whether looking further ahead is what [Foul Play](#stretch-8-foul-play-in-random-battle) does better.
   - First give `Rival::ask` in `play/tests/support/rival.rs` a time limit and test the adapter. A Foul Play that hangs
     now stops the whole run without a message.
   - When the best two actions of `ace` are close, spend a fixed amount of extra CPU in two ways: on more turns ahead, and
     on more imagined battles. Depth is the reason only if the first beats the second.
   - Then draw score against CPU for the better one, reusing the native search of the singles campaign where it fits.
     Easy choices keep the cost of `ace`.

Commands for step 1, from `play`, with `DIR` an empty directory outside `.work`. They were tried on 200 games and one epoch, not at this
size. The game numbers are unused so far:

```sh
export PLAY_LEARN=DIR PLAY_LEARN_THREADS=4
PLAY_LEARN_NET=ace PLAY_LEARN_FIRST=2000000 PLAY_LEARN_GAMES=17500 \
  /usr/bin/time -p cargo test --release --lib learn::collect -- --ignored --nocapture
PLAY_LEARN_NET=ace@mastermind PLAY_LEARN_FIRST=2100000 PLAY_LEARN_GAMES=5500 \
  /usr/bin/time -p cargo test --release --lib learn::collect -- --ignored --nocapture
PLAY_LEARN_TAPES=2000000.tape PLAY_LEARN_TEACHERS=ace PLAY_LEARN_SEED=1 PLAY_LEARN_OUT=ace_1 \
  cargo test --release --lib learn::train -- --ignored --nocapture
PLAY_LEARN_NETS=ace_1 PLAY_LEARN_RIVAL=ace PLAY_LEARN_FIRST=9200000 PLAY_LEARN_PAIRS=500 \
  cargo test --release --lib learn::screen -- --ignored --nocapture
```

- Build before timing. The game counts come from a busy host, so compare `user` plus `sys` of the two tapes. If they
  differ by more than 10%, extend the cheaper one from its next game number.
- Repeat `train` for starts 1 to 6 on each tape. `PLAY_LEARN_GAMES` set to 8750 or 2750 reads the first half.
- `PLAY_LEARN_NETS` takes all networks at once, separated by commas. `screen` prints one score for each, which is all the
  comparison needs.
- Record the CPU spent and the scores here. Keep both tapes on a park branch, as `park/20261223-play-learn` does.

## Porygon Play

An independent Tier 3 lane. It does not change [Competitive Pokémon intelligence](#competitive-pokémon-intelligence),
its seeds or its evidence. `make play` runs a Pokémon Champions battle (the default since
2026-12-24; Random Doubles stays available by format). The [Play guide](play.md) describes it.

### Pokémon Champions

`make play` starts Champions doubles in Regulation M-D (`FORMAT=champions`, `REGULATION=mc|md`,
`FORMAT=championsbss` for singles). The pinned donor `bd86e07` already carries versioned
regulations (M-C, M-D) with Champions Stat Points, Mega Evolution and balanced mechanics; Play
resolves a regulation to its explicit Showdown format id, so battle records pin both the
regulation and the engine revision. Teams are legal rental teams from the donor's competitive Sets
generator (both sides, derived from the recorded team seeds), or your own team by `--team FILE`
or the page's **Your team** import, checked by the pinned validator for that regulation and stored
packed in the record. Team preview (pick four, lead two), Mega Evolution and ranked visibility
(species at preview, never open team sheets) are playable end to end; the browser test plays a
whole imported-team Champions battle by clicking.

Searching opponents play Champions with a Champions planner: the hidden-set prior samples legal
Champions sets (competitive mode, the battle's regulation) and the imagined turns model Mega
Evolution (forme, types, ability, stats from the implied investment; the Mega forme persists on
switch-out). No learned evaluator rates Champions positions yet: `strategist` and `ace` keep
their names and effort but score imagined battles by playing them on, because their networks and
fitted weights were trained on Gen 9 random battles and that transfer is unmeasured. Team preview
choices currently come from the heuristic fallback, not a matchup model.

Evidence (2026-12-24, macOS arm64): `championsvgc` agrees with Showdown `1028cf7e` and the page
state agrees over 1000 battles (2,027,877 joint choices compared), with one known difference
class: 16 maybeTrapped switch choices beside an unrevealed Mega Gengar, where the page matches
Showdown and the engine seat's legal set is narrower (upstream seat reconstruction; seed and
analysis in [qualification](qualification.md#porygon-play-compatibility); not yet reported
upstream — filing in `spedr/pikapro-engine` needs the owner's consent). `championsbss` agrees
over 25 battles with the page compared. Hidden-set isolation, rental/import legality per
regulation, whole-battle completion for every opponent kind, and offline local play are covered
by `play/tests/champions.rs`, `isolation.rs` and the browser test. Best-of-3 formats are refused.

First strength baseline (2026-12-24, 25 mirrored pairs each from seed 900000, competitive rental
teams, `PLAY_STRENGTH_MATCHES` in `play/tests/strength.rs`): `search@250` scored 0.740
[0.569, 0.884] against `heuristic` at 41 ms CPU per decision, and `ace@250` scored 0.660
[0.456, 0.833] at 6 ms. The intervals are wide at this size; they show the Champions search beats
the heuristic baseline but do not yet rank `ace` against `search` at matched compute.

Next increments, in order:

- [ ] Grow the Champions strength panel (hundreds of pairs, matched compute, held-out competitive
  rental teams) until `ace` against `search` and against `heuristic` separate, and repeat on a
  second seed before treating any of it as a default.
- [ ] Preview and lead selection conditioned on the revealed roster, replacing the heuristic
  fallback for team requests.
- [ ] A usage-weighted hidden-set prior from legally reusable competitive team data; the current
  prior samples generator teams uniformly.
- [ ] Measure learned-evaluator transfer (rating Champions positions with the shipped networks on
  recorded Champions battles) before any Champions training; collect Champions self-play only
  after the measurements above show a baseline worth improving.
- [ ] Report the maybeTrapped seat issue upstream once consent is given; re-pin when the donor
  moves (the default regulation follows `Regulation::CURRENT` at the pin).
- [ ] A page team builder (species/move/item pickers) beyond text/packed import.

The aim is a doubles opponent that keeps getting stronger at the same decision time. A candidate
becomes the default when it meets all of these:

- It beats the current default over at least 500 mirrored pairs, with the lower bound of the 95%
  pair interval above 50%, at the same time limit per choice.
- It repeats that on a second fresh seed.
- Its p95 decision time is under 500 ms.
- It does not lose ground to any older opponent. Every opponent that was once the default stays
  selectable and unchanged.

`mastermind`, the third generation of learning, will not become the default. Its network and rules already play as
`ace`, for one twenty-sixth of its CPU. The full search is stronger only in Random Doubles, by 0.531 to 0.469. It stays a
benchmark in the strength matches and a possible teacher. Its pair results are on `feat/play-default`.

What the third generation showed, for the fourth:

- Reading the last move and Fake Out correctly, with a network from 225,000 games, scored 0.638 against
  `strategist` in quick games. The two changes were not measured apart.
- Rating again after one simple turn, at a weight of 0.35, scored 0.548 against the same network without it.
  A weight of 1 scored 0.437. Imagining the foe's search in every battle gained against strong
  opponents and lost five points against `heuristic`. Screen against weak opponents too.
- Wider networks, sixteen more inputs per Pokémon and distilling five networks gained nothing.
- Random error of 0.03 in the rating of each action pair cut the score to 0.379, so consistent ratings matter.
- Over 500 taped games the imagined sets held the real item at 99.98% of decisions, a hidden move at 99.7%
  and the whole set at 98.1%. The odds are too sure: an item given 74% was right 60% of the time. Ignoring all
  evidence about sets scored 0.493, so better beliefs are worth little here.

- [ ] Find a stronger independent doubles agent. `strategist` takes more than nine points in ten from
  both in the [Play guide](play.md#opponents), so they catch regressions but cannot rank candidates.
- [ ] Spend a longer limit well. `strategist` stops by itself at about 0.2 seconds on an M5 Max, so limits of
  500 and 1000 ms do not yet measure anything.
- [ ] Teach the network what it still cannot see: how long sleep, weather and terrain last, which move a
  Choice item locks, what a Terastallization changes against the bench, and what two partners do
  together. Judge each change by matches, not by loss.
- [ ] Draw the foe's whole team from what was seen, instead of each set mostly on its own. Correct the odds
  that are too sure. The `beliefs` test on the branch measures both.
- [ ] Compare the planner's own turn model with the engine on imagined positions, then let the engine
  settle close choices. Never copy the live battle for this.
- [ ] Offer analysis of a saved battle: estimated chances, other joint actions and where they
  disagree with the choice made. Label estimates as uncertain. Records stay out of training. Take the reviews of
  `feat/play-default` and run them with `ace`. Their test hits the 60 s read timeout of `play/tests/support/mod.rs` in a
  debug build. Fix the cause, do not weaken the test. Repeat the calibration, because it was measured with `mastermind`.
- [ ] Build the page with xts once it can compile `pkmn/ps`, and drop Node from the build.

## Competitive Pokémon intelligence

The Tier 3 campaign remains open. One million **experimental**
battles passed [full differential replay](qualification.md#million-game-differential-results).
Zero qualify as production experience.
All strength receipts through 60e5aae are invalid. See the
[evaluation record](intelligence-loop.md), [platform checks](platforms.md)
and [differential matrix](qualification.md).

## Grandmaster acceptance

**Reach a statistically supported 70% score against independently
qualified offline Foul Play at matched actual CPU, defeat multiple
independent opponents and demonstrate repeatable autonomous learning.**
All three gates must pass. Keep the campaign open through intermediate
milestones and unsuccessful experiments.

| Milestone | Competitive requirement |
| --- | --- |
| Silver | 35% against frozen Foul Play plus replicated population and structural transfer gains |
| Gold | 50% at matched CPU plus learned search gains and Random Battle transfer |
| Platinum | 55% at matched CPU with statistically supported superiority |
| Diamond | 60% across multiple budgets and team distributions |
| Grandmaster | 70% at matched CPU with independent replication across budgets and representative teams |

Freeze challenger, adapter, seeds, populations, budgets and analysis
before qualification. Use fresh disjoint draws, both seats, half credit
for draws, paired intervals and family error control across attempts
and endpoints. Require the simultaneous lower bound to clear 70% for
Grandmaster. Reject incomplete runs, unmatched spending and invalid
replays. Publish per-opponent scores, CPU, memory, work and failures.
Preserve v4 and historical champions. Corrected adapters need new baselines.

Require successive independently reproduced training cycles to improve
on frozen champions against multiple independent opponents and unseen
archetypes. Separate zero-shot transfer from retraining. Run a persistent
league with historical policies and exploiters, automated screening,
regression rejection and separate promotion holdouts. Compare synthetic
and teacher-assisted nonlinear policy/value training, information-set
search and counterfactual targets under equal budgets. Scale to 10M,
100M and 1B useful battles only while marginal gains replicate. Track
the cost of matching incumbent strength at one tenth of its CPU.

## Grandmaster evidence

**[Matched-CPU parity and learned search gains passed](paired-search.md#v11-competitive-result).**
The frozen 569273a `guarded-fitted-replies:5` scored 57.54% and
57.25% against v11 on separate Sets panels. The adjusted paired
lower bounds of 54.51% and 54.18% cleared 50% in both. All four
gains over Paced Visits and the raw filter passed. The [full Random Battle trial](random-battle.md#full-battle-result)
cleared eight of twelve transfer bounds. Gold remains open. Neither lower bound cleared 55%.

**[Silver passed](challenger.md#silver-qualification) for
`reserve-visits:10` at 691762f.** Against frozen v10 the same
challenger scored 47.56% and 47.85% with matched CPU and adjusted
one-sided lower bounds of 43.50% and 43.76%. It cleared all 24
native gains over epoch 64 and Student32 on two panels and three
team sources. All 2162688 native games replayed. Search improved on
standalone Lead48 in seven of twelve cells. It ran in 100% of Sets
games, 15.42% of hybrid games and 2.42% of Uniform games.

The [earlier Lead48 test](exchange.md#replicated-transfer-results)
missed two of twelve comparisons against Exchange48. The
[bounded projection](projection.md) scored 919/2048 (44.87%,
adjusted paired interval 40.04–49.71%) on fresh Sets. Retain
46eef5c as the v4 search benchmark. The challenger shares
poke-engine with Foul Play. Actual CPU budgets were unmatched in v4.

The [v5 development baseline](arena.md) at 978f7c3 scored 45.12%
on 512 fresh games within the declared process CPU tolerance. The
paired interval includes parity. Keep visits as search control.
The [sampling and advice screens](projection.md) and [teacher
ablations](student.md) did not justify replacing either incumbent.
The [two intervention models](student.md#choosing-between-two-policies-by-intervening-once)
used 65536 paired trials. Neither cleared a development screen.
Retire evaluation schedules 308019200, 311296000, 314572800 and
317849600 including all three opponent windows in each.

The [v7 development baseline](arena.md#matched-v7-development-baseline)
scored 238/512 (46.48%, adjusted paired interval 36.53–56.44%).
Both windows matched process CPU with Visits at up to 22000 iterations.
Three earlier settings failed matching. Retire 32 pairs at 337510400
and 128 pairs at each of the eight [window starts](arena.md#v7-process-cpu-calibration).
Keep this as a spending control. V7 left parity and learned gains open.

The [v8 development baseline](arena.md#matched-v8-development-baseline)
scored 236/512 (46.09%, adjusted paired interval 36.14–56.05%).
Visits21k and v8 matched process CPU in both windows. Keep this control
for v8. Retire four pairs each at 386662400 and 389939200, 32 pairs
at 393216000 and 128 pairs each at 396492800 and 399769600.

The [v9 development baseline](arena.md#matched-v9-development-baseline)
at 6551dac scored 234/512 (45.70%, adjusted paired interval
35.75–55.66%). Paced Visits matched process CPU in both fresh windows
and retained all ten reverse contradictions. Keep this spending
control for v9. Retire 128 pairs at each of 416153600 and 419430400.

The [v10 development baseline](arena.md#matched-v10-development-baseline)
at 32fe0a4 scored 482/1024 (47.07%, adjusted paired interval
40.03–54.11%). Both windows matched spending. Retire the 64
calibration pairs at 488243200 and 256 pairs at each of 491520000
and 494796800. Keep Paced Visits with ten batches as the v10 control.

The [common-seed controls](projection.md#search-prior-size-and-fallback)
lost 15 wins against v7 and 26 against Simple when search was removed
over 64 games each. Compute also fell sharply. The smaller prior
increased fallback use. Neither prior size nor fallback choice had
a clear score effect. Retire 32 pairs each at 367001600 and 370278400.

The [active set model](reconstruction.md#calibrating-the-active-opponents-set)
reduced held-out Brier loss. It [did not improve play](projection.md#active-set-results).
Visits scored 244/512 against v7 and 219/256 against Simple versus
241 and 209 for fitted weights. One control window missed CPU matching.
Retire 16 pairs at 373555200 and 128 pairs at each of 376832000,
380108800 and 383385600. Keep Visits as search control.

The [paired Visits experiment](paired-search.md) at 5f6af6d trained
on 2251 close decisions. Eight continuations scored 95/192 against
v7 versus 93 for Visits and 97 for one continuation. Against Simple
it scored 157/192 versus 164 for both controls. All paired intervals
include zero. Preserve Visits. Retire the 96 seed pairs starting at
324403200 and 327680000 from qualification.

The [continuation comparison](paired-search.md#do-student32-preferences-transfer-to-visits)
found 17 agreements and 16 reversals among 123 close roots. At least
one policy tied on the other 90. Split halves of Visits also disagreed
on 10 of 23 jointly decisive roots. Label reliability remains open.

On the next 32 games, [eight-trial Visits repeats](paired-search.md#repeatability-on-eight-shared-trials)
agreed on 39 roots, reversed on eight and tied in at least one run
on 91. Signed agreement exceeded Student32 by 0.1694 with standard
error 0.0723 across 13 contributing team seeds. These are development
data. Keep seeds 324403216–324403231 retired from qualification.

The [first Visits-trained judges](paired-search.md#first-visits-trained-judges)
used the same 138 positions. Visits scored 31/64 against v7, Value
27/64 and Policy 26/64. All 192 games replayed. No arm met CPU
tolerance. Retire 334233600–334233631. Keep Visits as teacher.
On [123 disjoint development roots](paired-search.md#out-of-training-preference-check)
neither model improved seed-averaged score. Keep both as rejected
controls. Avoid scaling the same training recipe.
The [selective override](paired-search.md#selective-overrides) also
lost ground. [Fresh beliefs](paired-search.md#fresh-beliefs-on-reversals)
gave four jointly decisive comparisons, all on one seed. Three agreed
and one reversed. That sample cannot establish label reliability.

The [matched continuation test](paired-search.md#all-visits-results)
used Visits22k for the first reply and both continuations. Two
independent filters agreed on 64 test roots, reversed on 35 and
tied in at least one on 119. The frozen override gained 1.17 points
on simulated outcomes with a one-sided lower bound of −2.52 points.
Keep Visits and retire both reused v7 windows for learning evaluation.
No successor earned a live screen.

The [Lead48 counterfactual policy](exchange.md) cleared all six paired
comparisons against epoch 64 on fresh Sets, Uniform and hybrid teams.
It cleared five of six against Student32. The full test passed 14 of
18 comparisons. The lab retained [Student32](student.md) as the Sets
development incumbent. Keep [epoch 64](transfer.md) as the external
learned control and guided as the solver control. The [v4 pilot](arena.md)
was inconclusive and compute was unmatched.

The three frozen [exchange experiments](exchange.md) completed 1048576
replay-verified evaluation games in total. They are experimental.
Rebuilding both training stages from Student32 reproduced the committed
weights byte for byte on the development host. No jobs remain active.
To reproduce, run each command separately. The hybrid and lead commands
exit nonzero after printing their failed gates.

```sh
cargo build --release --offline --locked -p porygon --bins --examples
f=crates/porygon/tests/fixtures
target/release/examples/transfer frozen "$f/exchange48.txt"
target/release/examples/transfer hybrid "$f/exchange48.txt"
target/release/examples/transfer leads "$f/lead48.txt"
```

## Sequence

1. Prioritize opponent hypotheses and a second learning generation.
   The [switch audit](random-battle.md#which-switches-the-sampler-can-see)
   recovered 218 of 218 already visible targets in at least one
   world and only 31 of 717 unseen targets. Distinct species
   already filled 97.9% of hidden slots.
   [Public switch preferences](random-battle.md#learning-likely-switch-destinations-in-ou)
   fit on 4096 OU games. The [diagnostic](random-battle.md#ou-switch-preference-result)
   reduced Brier loss from 0.72050 to 0.58272 on 1851 switches.
   [Targeting proposals](random-battle.md#five-world-coverage-results)
   raised unseen support from 907 to 1212 of 22667. It failed
   calibration in both panels. [Full-prior calibration](random-battle.md#full-prior-calibration)
   recovered 44 of 717 unseen targets on the fitting data.
   [Both archived panels](random-battle.md#full-prior-coverage-result)
   cleared coverage. Targeted expansion offered 1482 of 22667
   unseen responses against 907 originally. Measure retention
   and visits with the same five worlds before fresh matched
   decision tests. Keep the 84 Crowned-form misses in the
   baseline and qualify battle-start forms separately.
   Freeze the original zero-shot studies throughout.
   Train [search allocations](paired-search.md#learning-how-much-search-an-action-deserves)
   on paired terminal regret and [choose among them on wins](paired-search.md#training-on-entire-matches).
   All six [calibrations](paired-search.md#allocation-spending-result)
   matched CPU with no late decisions. Retire the smoke and both
   spending windows from 1045299200 through 1051852800. Keep six
   fixed batches. Retire the [12288 selection games](paired-search.md#choosing-on-match-scores)
   starting at 1055129600. Narrow scored 53.61% on training.
   [Narrow validation](paired-search.md#narrow-validation-result)
   scored 52.20% and 54.00% at 1058406400 and 1061683200.
   The first lower bound was 49.25%. Retire both windows and
   close [paired v11 transfer](challenger.md#transferring-the-narrower-reply-policy)
   without trying a different contender. Keep all five stages
   from 1127219200 through 1146880000 excluded.
   Retire all 8192 draws at each of 1140326400 and 1143603200
   after roster collisions before play. All 16 [smoke games](challenger.md#paired-deadline-smoke-result)
   replayed without late requests. Both cost checks missed. Retire
   1127219200. The conditional calibration was never opened.
   [Estimate what each reply is worth](paired-search.md#what-one-opponent-reply-is-worth)
   by playing every distinct move the three searches choose.
   The [learned intervention](paired-search.md#marginal-reply-result)
   improved 41 diagnostic choices and worsened 24. Its lower bound
   crossed zero.
   [Measure when to spend Tera](paired-search.md#what-spending-tera-changes)
   with paired continuations on the same move and target. Compare
   [early and full decisions](paired-search.md#the-value-of-a-second-pass)
   to learn when the second search pass earns its cost. The
   [signed rule](paired-search.md#second-pass-diagnostic-result)
   would stop on 12987 of 50840 decisions. It still needs the
   live comparison to measure the benefit of deeper searches. The
   [two additional direct tests](paired-search.md#direct-tests-of-marginal-replies-and-search-depth)
   reserve separate draws from 1068236800 through the final
   schedule at 1097728000. [Calibration passed](paired-search.md#direct-policy-cost-checks)
   with six marginal and eleven Depth batches. Retire both smoke,
   calibration and unused confirmation ranges. Neither direct
   trial has started. Retire the deadline smoke at 1064960000. Use
   [symmetric decision deadlines](arena.md#symmetric-decision-deadlines)
   on new tournaments. Retire the [256 rehearsal pairs](arena.md#a-real-late-decision-in-the-rehearsal)
   at 1101004800. One late Foul Play request incurred a forfeit.
   Both players passed reliability, but the challenger underspent
   by 10.03%. Calibrate on fresh draws before any new tournament.
   Use [paired match scores](paired-search.md#training-a-reply-policy-on-paired-match-scores)
   to measure the marginal effects of four search priorities.
   [Replayed](paired-search.md#replaying-the-paired-policy-shifts)
   all 128 smoke games at 1104281600. Train on 4096 pairs at
   1107558400 with opposite settings on the same rosters. Reserve
   independent tests from 1110835200 through 1123942400.
   Preserve all frozen rules, draws and v4 through v11.
   [V11](arena.md#v11-and-taunt-on-the-last-affected-turn) fixes
   the last-turn Taunt projection on a pivot replacement. Retire
   all retries of 806093700 and the four [v11 smoke pairs](paired-search.md#matched-v11-comparison)
   at 891289600. [V11 calibration](paired-search.md#v11-spending-result)
   passed all six spending checks. Retire 894566400 and 897843200.
   The [matched trial](paired-search.md#v11-competitive-result)
   passed all six endpoints. Retire 901120000 and 904396800.
   Retire both [250 ms windows](challenger.md#a-slow-v11-request).
   Three Foul Play requests crossed the ceiling. All 14251
   completed games replayed natively and against Showdown.
   Test the same player [with a 500 ms ceiling](challenger.md#fresh-55-test-with-a-500-ms-ceiling)
   at 1038745600 and 1042022400, retaining the matched CPU gate.
   [V10](arena.md#v10-and-successive-ice-face-changes) addresses the
   intermediate Eiscue form assertion on the failed v9 allocation
   screen. Retire seed 465305825 and four smoke pairs at 484966400.
   Keep v10 for the frozen comparisons and retain all incomplete runs.
   The [v9 correction](arena.md#internal-actions-and-v9) restored
   switches on 120 of 69936 recorded requests. Visits21k missed
   [CPU matching](arena.md#v9-fixed-work-calibration) on both repeats
   after a helper rebuild. Retire four pairs at 409600000 and all
   calibration attempts on 32 pairs at 412876800. The mixed budget
   matched spending. Preserve that control and test strategic changes
   against fresh draws under the same CPU gate.
   [V7](arena.md) resolved three critical Body Press contradictions
   on replay. The [public hit audit](arena.md#public-hit-audit) resolved
   both Avalanche contradictions at 298188926 offline.
   [V8](arena.md#v8-live-inference) removed five Avalanche contradictions
   and the Slow Start warning in 1024 replays. An [expanded prior](arena.md#missing-sets-in-the-reverse-checks)
   cleared ten of the 29 v8 and v9 empty intersections, including
   396492811 P2 request 15. [Isolated roll controls](arena.md#isolated-reverse-damage-controls)
   cleared ten other v8 checks across Unaware, Tablets of Ruin and
   Comatose. [Stage and Tera controls](arena.md#stage-and-tera-ghost-controls)
   cleared four v10 checks on the original prior. The expanded prior
   cleared three more on its own. Across [8192 v11 games](arena.md#testing-v11-damage-inference-across-switches),
   the stages control cleared 33 warnings. Public Tera on reentry
   cleared six within the 292-game Zoroark subset. Qualify combined
   corrections on untouched channels. Preserve the benchmark prior.
   Use the [first-hit controls](arena.md#first-hit-attribution-and-event-order)
   to test donor roll corrections. Keep unexplained reverse checks open.
   Retire v7 smoke seed pairs 321126400–321126403.
   A [terminal value model](paired-search.md#external-forecast-results)
   trained on Visits self-play reduced external Brier loss from
   0.176208 to 0.156248 versus the recalibrated donor. The
   [one-turn forecast](paired-search.md#forecast-screen-results)
   passed all spending checks but none of four improvement tests.
   Retire calibration at 498073600 and all four windows from
   501350400 through 511180800. The [blended leaf test](paired-search.md#blended-leaf-results)
   also matched spending but failed all four comparisons. Retire
   smoke at 543948800, calibrations at 547225600, 550502400 and
   576716800 through 586547200 and all four screen windows from
   553779200 through 563609600. Keep Paced Visits as the teacher.
   The [common root](joint-search.md#confirmation-and-frozen-screen)
   met its final calibration. Retire the smoke at 694681600 and
   calibrations at 697958400 through 707788800, 789708800 and
   792985600. The prior exceeded the cap at 711065946. Retire all
   four windows at 711065600 through 720896000. Both deadline
   regressions [passed on repeat](joint-search.md#stopping-between-shared-updates).
   The [incomplete screen](joint-search.md#frozen-comparison-outcome)
   retained and replayed 24564 games. All [agreed with Showdown](qualification.md#common-root-differential).
   The scoring command refused the incomplete experiment.
   The [reply fits](paired-search.md#reply-prediction-results)
   reduced Brier loss against v10. The extra gain from concealing
   our sets failed the external bound. The [live reply screen](paired-search.md#reply-screen-results)
   gained 9.84 points against v10 but missed one spending gate and
   both Simple contrasts. Retire smoke at 609484800, calibrations at
   612761600 and 616038400 and all four windows at 642252800 through
   652083200. The [v10 replication](paired-search.md#interrupting-a-long-batch)
   failed the wall ceiling at 806093116 and the adapter at 806093700.
   [24512 completed games](paired-search.md#incomplete-v10-comparison)
   replayed. Retire both windows and
   both reserved calibrations at 796262400 through 806092800 and
   the four guarded smoke pairs at 855244800. [Guarded calibration](paired-search.md#guarded-calibration)
   passed all six cost checks. Retire both reserved calibrations
   at 858521600 and 861798400. The guarded v10 comparison failed
   on [Taunt](arena.md#v11-and-taunt-on-the-last-affected-turn) at
   865076618. Retire the retry and both windows at 865075200 and
   868352000. All [24532 committed games](paired-search.md#guarded-v10-outcome)
   passed native replay and the [Showdown comparison](qualification.md#guarded-trial-differential).
   Keep the v11 trial separate.
   The [six-batch direct comparison](paired-search.md#direct-search-improvement)
   beat its Paced Visits teacher twice at matched CPU (58.64% and
   60.84%). Retire the smoke through both direct windows beginning
   at 809369600 through 822476800. All [5120 parent games](paired-search.md#self-play-archive)
   replayed. Both [value refits](paired-search.md#value-refit-result)
   missed their lower bounds. [Both reply refits](paired-search.md#reply-refit-result)
   improved held-out Brier loss. Masking cleared the simpler refit
   too. Retire both splits at 825753600 and 829030400. Reserve [two direct comparisons](paired-search.md#direct-tests-of-the-next-generation)
   at 924057600 through 953548800. Both [four-pair tests](paired-search.md#running-the-two-fitted-players)
   replayed. Retire 924057600 and 940441600. [Calibration](paired-search.md#next-generation-calibration)
   passed for refit. Retire 927334400 and 930611200. Masked exceeded
   the parent by 10.18%. [Shorter timed follow-ups](paired-search.md#masked-confirmation)
   passed confirmation. Retire 943718400 and 946995200.
   The [refit trial](paired-search.md#direct-refit-result) matched
   CPU and scored 46.83% and 47.61% against its parent. Keep the
   parent. Retire 933888000 and 937164800.
   The [masked trial](paired-search.md#direct-masked-result)
   scored 45.90% and 45.17% at matched CPU. Keep the original
   allocation and retire 950272000 and 953548800.
   [Single-reply sampling](paired-search.md#sampling-result)
   scored 50.68% and 49.02% at matched CPU. Neither lower bound
   cleared 50%. Keep the shortlist and retire 907673600 through
   920780800 including both spending windows.
   At [fixed reply capacity](paired-search.md#fixed-capacity-ranking-result)
   the new ranker retained 77.81% of actions. Only the gain over
   the original filter cleared the bound. Keep both rankings in
   development.
   The [choice predictor](paired-search.md#choice-prediction-results)
   retained 97.69% of the parent's final actions on held-out games.
   The [smoke run](paired-search.md#running-the-shortlist)
   replayed all eight games. [Calibration](paired-search.md#player-shortlist-calibration)
   matched the parent's cost. The [trial](paired-search.md#player-shortlist-result)
   scored 49.95% and 50.24% with both lower bounds below 50%.
   Retire 999424000 through 1012531200 and keep the full player menu.
   The [paired attempts](paired-search.md#fitted-intervention-result)
   replayed 19766 continuations under the fitted parent. Both
   override rules failed on the diagnostic split. The [tactical
   rankings](paired-search.md#close-action-ranking-result) recovered
   all 2037 decisive training pairs. None cleared its lower bound
   on the diagnostic split. Keep the vote winner and reserve both
   splits for development.
   Keep the independent opponent requirement
   for general promotion.
   Both [full-policy fits](paired-search.md#full-policy-results)
   improved held-out Visits imitation. Retire the smoke, training
   and test draws at 442368000, 445644800 and 448921600. The
   [allocation trial](paired-search.md#allocation-results) failed
   on three partial blocks and low spending. Retire calibration
   at 458752000 and 462028800 and all four trial windows from
   465305600 through 475136000. Keep the all-Visits intervention labels for
   development. Reserve fresh seeds for every generation. Calibrate spending separately
   from the screen. Require two fresh matched-CPU windows before
   promotion. Only a replicated improvement can teach a second generation.
   Test alternate observation-conditioned priors on shared positions
   with matched work and measure transfer to a second independent opponent. Retire all
   projection trial and pilot draws, including the invalid 7k schedule.
2. The [opening matrices](exchange.md#full-opening-matrices) established
   a larger Lead48 gain against fast opponents on all three populations.
   The mixed head did not beat Lead48. Retire the training draws at
   452198400 and three evaluation windows starting at 455475200.
   The [first voluntary switch](exchange.md#first-switch-results)
   improved on Lead48 overall against both opponents on Sets and
   hybrid. It passed 14/24 comparisons. Keep Lead48 and Exchange48
   frozen. Retire all four training and 24 evaluation windows at
   478412800 and 481689600. Diagnose why switching contributes less
   on Uniform and test a more selective policy against both controls.
   The [two Lead48 panels](exchange.md#replicated-transfer-results)
   passed 34/36 paired comparisons on 7077888 verified games. Retire
   all three schedules starting at 668467200, 671744000 and 688128000
   and the five test pairs at 665190400. Keep both interrupted runs
   out of scoring. The [combined challenger](challenger.md#where-search-contributed)
   replicated native transfer with the same competitive controller.
   Retire the smoke, calibration, external and two native panels
   from 766771200 through the final 786432000 schedule. On retired
   Lead48 paths [public completion](challenger.md#five-world-coverage)
   increased five-world coverage from 39 to 13345 of 13486 Uniform
   decisions. All six support checks passed. The [completion panels](challenger.md#transfer-with-completed-teams)
   reserve 1015808000 through 1028915200 for the two filtered
   players, completed Visits and Lead48. All [192 smoke games](challenger.md#playing-the-four-controllers)
   replayed and [calibration](challenger.md#completed-team-calibration)
   matched on each source. Keep six batches through both panels.
   Preserve independent opponent holdouts.
3. The [first-turn benchmark](reconstruction.md#first-observed-turn)
   retained proposals in 351/512 games without refills. Matched Tera
   Brier loss rose from 0.610109 to 0.679830. Fresh proposals recovered
   82 games and reduced matched loss to 0.612087 at higher work.
   At [equal counts](reconstruction.md#holding-particle-count-fixed)
   filtering reduced loss by 0.017331 on surviving games. The
   [common-draw cache comparison](reconstruction.md#common-draw-results)
   matched CPU in all four windows without establishing a score gain.
   Retire the two calibration and four test schedules. Keep the guided
   controls frozen. Require calibration gains and evidence of useful
   search coverage on shared positions before another refill trial.
   The [expanded prior](reconstruction.md#prior-screen-results)
   lowered fallbacks but failed all four score comparisons despite
   matching CPU in every window. Retire smoke at 655360000,
   calibration at 658636800 and 661913600 and all four windows
   from 675020800 through 684851200. Keep the 4096-team prior.
4. The [archived differential](qualification.md#archived-arena-decisions)
   matched all 4608 bounded v4, v5, v8, v9 and v10 games including trapped,
   locked, revival, Illusion and recharge events on recorded paths.
   All 224 [alternative switches](qualification.md#alternative-switches)
   under possible trapping agreed, including 110 refusals. Preserve
   the conservative upstream policy. The [512 v3 games](laboratory.md#v3-intervention-replay)
   passed the same differential. The single-factor replay cleared
   all 12 Avalanche cases. V9 retained 18 of 33 discrepancies. The
   [transition audit](arena.md#move-order-and-same-name-volatiles)
   isolated four retracted Scarf assignments and two premature Throat
   Chop removals. V6 retained both Substitute effects. On
   [8192 v11 channels](arena.md#checking-v11-move-order-against-recorded-items)
   the order control removed four errors and one correct assignment.
   Throat Chop survived both same-name uses. Keep v11 frozen. Test
   the remaining Illusion case before considering a new adapter.
   The [same-update guard](arena.md#same-update-guard) retained 312
   entries at seven events including 419430433 P2 request 18.
   Restoring the [public Tera tag](arena.md#tera-on-an-illusion-users-return)
   cleared 419430486 P1 request 15. Qualify on fresh player channels.
   Compare fixed work, matched CPU and deadlines separately.
5. The [rebuildable catalog](intelligence-loop.md#million-game-catalog)
   contains two million accepted opening selections from 507904
   matchup groups. Its [roster estimates](intelligence-loop.md#roster-and-lead-results)
   passed all nine team-selection contrasts. All six fixed-team
   lead contrasts failed. Keep the experimental team effect separate
   from in-battle strength. Retire the aborted windows at 619315200,
   622592000 and 625868800, the tests at 629145600 and all three
   windows from 632422400 through 638976000. The [counterfactual lead
   fit](intelligence-loop.md#counterfactual-lead-results) cleared four
   of six comparisons each against fastest and empirical openings.
   The augmented fit beat the plain fit in none. Retire the six
   windows at 724172800 through 740556800. The [equal-work team
   selection test](intelligence-loop.md#equal-work-team-selection-results)
   passed 24/24 contrasts on two panels. Retire tests at 743833600
   and the six windows from 747110400 through 763494400. Test
   whether the effect persists with the strongest search continuation
   on fresh families.
   The [Metamon sample](metamon.md) has 103 missing live actions and
   1024 observed live labels within parser candidate masks. Recover
   exact request masks and revelation history. Verify rights and tokenizer mapping
   before training or loading pretrained weights.
6. Both musl platforms passed the named OU matrix and the [strategic
   arena replay checks](platforms.md#strategic-arena-on-linux-musl).
   Retire 16 pairs at 403046400 and eight at 406323200. Check live
   Python bridge support separately. The [Random Battle opening prior](random-battle.md#opening-calibration)
   improved lead move and Tera forecasts. Reserve error rose. Retire
   the 131072 bank keys at 514457600, 8192 evaluation draws at
   517734400 and the tests at 521011200–521011202. [Zero-shot play](random-battle.md#zero-shot-results)
   cleared the epoch 64 comparisons for Student32 and Exchange48
   against both donor policies. Retire 32768 draws apiece at 524288000
   and 527564800 and tests at 530841600–530841607. [Opening rollouts](random-battle.md#opening-rollout-results)
   gained 1.78 points in self-play alone. Retire 8192 pairs apiece
   at 534118400 and 537395200 and tests at 540672000–540672006.
   [Simulated replies](random-battle.md#reply-model-results) gained
   3.06 points against Simple with a matching reply policy and
   replicated the self-play gain. The mixture cleared only one rival.
   Retire 8192 pairs apiece at 566886400 and 570163200 and tests at
   573440000–573440006. The [common selector](random-battle.md#common-selector-results)
   cleared all three unmodified openings, including the held-out
   rival. Zero gains cleared the pooled control. Retire 32768 pairs
   each at 596377600, 599654400 and 602931200 and the six tests at
   606208000. The [next request pilot](random-battle.md#after-the-first-exchange)
   found four matching simulations in 1086 of 2724 eligible decisions.
   Retire 512 pairs each at 832307200, 835584000 and 838860800 and
   eight tests at 842137600. The [next request](random-battle.md#next-request-results)
   cleared Simple and Exchange48 but missed held-out Student32.
   Retire 32768 pairs each at 845414400, 848691200 and 851968000.
   The [opening search trial](random-battle.md#opening-search-results)
   passed five of six bounds on 589824 games. Retire the smoke,
   both calibrations and all three trials at 871628800 through
   888012800. The [full battle sampler](random-battle.md#full-battle-verification)
   searched 707 of 741 nontrivial requests. Retire eight pairs at
   956825600. [Calibration](random-battle.md#full-battle-calibration)
   passed all three spending checks. Retire the six calibration and
   confirmation windows from 960102400 through 976486400. The
   [full trial](random-battle.md#full-battle-result) passed all
   spending and coverage checks on 73728 games. Both gains over
   Visits passed against Exchange48. Neither passed against Simple
   or Student32. Retire both panels from 979763200 through
   996147200. The [reply audit](random-battle.md#which-replies-survive-search)
   found 238 of Simple's 239 Tera moves in sampled worlds. Only
   31 survived pruning. OU self-play and Simple had opposite
   switch forecast errors. Close the [Narrow transfer windows](random-battle.md#narrow-reply-search-in-random-battle)
   through 1189478400. Retire 1150156800 after all [48 smoke games](random-battle.md#narrow-deadline-smoke-result)
   replayed. Narrow missed direct validation. Keep the remaining
   windows excluded without playing them.

## North star and constraints

Full pinned game-data and mechanics coverage across historical and contemporary official and community formats; explicit generation, format, ruleset revision, legality, visibility and battle type. First qualify Gen 9 OU singles (6v6, pinned Showdown rules); Gen 9 Random Battle and Gen 1 OU are next research lanes, then VGC doubles and historical formats. Do not claim all formats from data coverage alone. Support headless offline execution. Rust-first runtime, minimal dependencies, macOS arm64 and Linux musl; adopt fleet XSH/Buildlib where qualified. Forge/compiler and Crabc/runtime experiments are optional, never blockers. No cloud dependency or UI required.

## M0 — donor bake-off and contracts

The [native Pikapro probe](m0-native-probe.md) exercises two validator-approved
6v6 rosters, four real headless donor battles and same-donor replay, with
bounded legal decisions and an opponent-item observation check. It is
experimental (zero qualified battles). The bounded paired runner now swaps the
two rosters at each seed, verifies same-donor replay, and checks that its receipt
is invariant to worker count. The pinned official Showdown oracle is admitted
via `probes/pikapro/scripts/provision-oracle.sh` and all four exported replay
scenarios match on mechanics, requests and all four projections.
The macOS differential sweep now covers all 67 target families the donor
accepts for Gen 9 OU. Targeted fixtures can contain illegal sets and
must stay out of training.

- [x] Pin the [experimental sources and notices](m0-native-probe.md#reproducing-the-source-and-notice-inventory), build instructions, [support matrix](qualification.md#format-and-backend-support) and known defects. Track code, game data, weights and assets separately. Binary distribution remains outside this evidence.
- [x] [Evaluate six pinned donors](m0-native-probe.md#donor-and-rights-screen) with source and executable checks. Pikapro adjudicates experimental games. Keep poke-engine for search and Foul Play as an offline rival. The compact Gen 1 interface and the two other Rust engines have [narrower evidence](m0-native-probe.md#alternate-mechanics-references).
- [x] Use pinned [Pokémon Showdown](https://github.com/smogon/pokemon-showdown) as executable rules and data oracle (admitted via `probes/pikapro/scripts/provision-oracle.sh`; all four fixture seeds match); [pkmn/ps](https://github.com/pkmn/ps), [pkmn/smogon](https://github.com/pkmn/smogon), [pkmn/randbats](https://github.com/pkmn/randbats), [pkmn/stats](https://github.com/pkmn/stats), [damage-calc](https://github.com/smogon/damage-calc) for adapters, priors and independent damage tests.
- [ ] Compare identical legal teams, policies, workload, rules and output modes on target platforms; report coverage, divergences, turns/s, decisions/s, battles/s, branch/s, allocations, RSS, bytes/game and scaling. Include realistic lengths, worst cases and instrumentation overhead. Seed-identical only if RNG semantics match; otherwise replay explicit outcomes or compare distributions. Select production backend and fallback; do not maintain redundant engines without benefit.
- [x] Implement [versioned Gen 9 OU fixtures](battle-contract.md#gen-9-ou-interchange-v1), a native packed-team codec, submitted command import and export and spectator output. The first [33 differential battles](qualification.md#registered-teams-and-submitted-commands) used 66 validator-approved registrations.

## M1 — qualified vertical slice

- [x] Reproduce the [pinned dex, learnsets and OU rules](m0-native-probe.md#compiled-dex-and-validation-rules). Compile generated tables twice, hash inputs and outputs, check dense IDs and generation overrides, and compare the donor's compiled validation preset with Showdown. The production candidate still uses the pinned donor tables.
- [ ] Validate every selected team, implement legal actions and decision phases, preserve hidden info, exact damage and mechanics, seeded chance, termination and replay. [In-memory restoration](platforms.md#mid-turn-restoration-on-three-targets) passed 7689 submission points on all three targets, including after one player committed. [Persistent checkpoints](platforms.md#persistent-checkpoints-for-registered-teams) reproduced the registered Gen 9 OU fixture on all three targets and 1482 additional continuations on macOS. Qualification of the underlying mechanics remains open.
- [ ] Differential test selected format vs Showdown: mechanic fixtures, legal randomized games, shrinking first divergence, unsupported-action rejection. The [million-game inventory](qualification.md#counts-and-missing-events) accounted for 28724471 move announcements. [Eight targeted battles](qualification.md#playing-the-eleven-missing-moves) exercised all 11 unplayed moves, including Tera and item interactions. Extend silent effect and clause coverage. Check cross-platform replay and branch isolation. Keep unresolved cases explicit.
- [ ] Deliver a headless battle CLI, local oracle adapter and native backend; fail closed on unsupported formats, never silently train on invalid simulations.

## M2 — battle factory

- [ ] One-command local arena with manifest, pinned rules/data/engine/agent identities, team source, deterministic match IDs and independent RNG streams, paired side-swapped matches, bounded workers, time/node budgets, restart-safe shards and idempotent merge. The [guarded v11 runner](laboratory.md#running-adjudicated-tournaments) freezes both scoring gates, checks every block and resumes verified work. General arena qualification remains open.
- [ ] In-process native agents for hot path; framed external protocol for independent agents. Agents receive only legal observations. Model/search failures and timeouts tracked separately from ordinary wins/losses; explicit adjudication.
- [ ] Store compact action streams, initial teams, outcomes, chance/seed and provenance; optional per-decision policy/value/compute targets. Immutable checksummed Zstd shards; SQLite catalog and derived indexes; Parquet export for analysis/training only as justified. No per-turn database writes in hot path. Audit storage and retention.
- [x] Demonstrate 1,000,000 completed battles locally with [corpus-level qualification](qualification.md#million-game-differential-results) against pinned Showdown. Count failed and aborted games separately. Verify reproducibility across worker counts, resumed execution, sample replay integrity and output checksums. Record hardware, wall time, CPU hours, measured throughput, RSS, storage and commands. Production support still depends on M1.
- [ ] Optimize fixed-size branchable state, zero steady-state allocation, compact action IDs, worker-local buffers, profiling and cache locality. Compare copy vs undo and batching empirically; no unsafe optimization without invariants and tests.

## M3 — experience and knowledgebase

- [ ] Audit and import [Metamon](https://github.com/UT-Austin-RPL/metamon), [parsed replay dataset](https://huggingface.co/datasets/jakegrigsby/metamon-parsed-replays), [PokeChamp](https://github.com/Marvelrex/PokeChamp), [Showdown replays](https://replay.pokemonshowdown.com/) and [Smogon usage](https://www.smogon.com/stats/) subject to licenses and terms; distinguish observed, inferred, unknown and synthetic data. Deduplicate by source/identity; split by time/team/agent to avoid leakage. The [Metamon sample](metamon.md) and [other source metadata](intelligence-loop.md#human-replay-and-usage-sources) remain isolated. Additional imports need documented data rights and sufficient observation provenance.
- [ ] Layered knowledge: immutable game facts; raw trajectories; contextual action/outcome statistics; counterfactual estimates; learned policy/value/belief; strategy and matchup matrices. Every statistic keyed by rule revision, observation schema, agent/opponent population, sample size, uncertainty and provenance.
- [x] Query matchup, decision, team and evidence for the experimental Gen 9 OU opening catalog. [Matched counterfactual rollouts](intelligence-loop.md#matched-opening-actions) separate observed rates from the effect of attempting each shown action. SQLite serves rebuildable aggregates and the original shards retain trajectories for training. No counterfactual score is a label for a different continuation policy.

## M4 — classical decision engine

- [ ] Reuse Foul Play or poke-engine via adapter when qualified; implement damage/speed inference and Bayesian opponent-set beliefs, observation-safe caching, simultaneous-action MCTS with chance sampling, policy-guided search and exact tractable endgames. Never pass actual opponent secrets to policy or determinization.
- [ ] Compare equal wall-clock/CPU/node budgets against random, heuristic, imported Foul Play and other reproducible agents; calibrate value estimates. Show held-out paired win-rate gain with intervals and compute/memory accounting, not cherry-picked games. Establish frozen benchmark suite before tuning.
- [x] First end-to-end success for [team construction](intelligence-loop.md#equal-work-team-selection-results). A rebuildable catalog from one million games improved heuristic-v2's roster choices against frozen no-knowledge and shuffled controls at equal selection work and matched selection CPU. Both panels held out teams and opponent seeds. The same payoff table served all arms. An equal-CPU gain in battle on assigned teams remains open.

## M5 — learning and generalized strategies

- [ ] Integrate compatible pretrained Metamon models and agents; compare small native sparse/quantized value/policy/belief networks vs larger research baselines. Train optional offline tooling; native inference benchmarked. Optimize strength per CPU-second, not model size.
- [ ] Diverse league of historical champions, specialists, exploiters and independent algorithms; preserve checkpoints, payoff matrices and nontransitive matchup evidence. Use population-based training, active experiment selection, targeted counterfactuals and game-theoretic methods (OpenSpiel, information-set MCTS, CFR/PSRO) only where measured useful. Approximate exploitability honestly, no claims of exact full-game equilibrium.
- [ ] Separate human-prior and synthetic-only experiments; hold out teams, archetypes, formats and agent families. Demonstrate transfer and uncertainty calibration, not merely self-play Elo.
- [ ] Team construction: legal species, sets, items, abilities, EV/IV/nature, Tera, leads, synergy and matchup optimization; evolutionary search with independent evaluation against a population, not one opponent. Discover counterstrategies and robust metagame compositions.
- [ ] Qualify additional formats and compete against established [PokéAgent](https://pokeagentchallenge.com/) benchmarks subject to competition rules; external online participation only when authorized. Publish reproducible evidence.

## Operating posture

Tier 3 independent work may be intensive. Keep the campaign independent.
No paid compute, mass external traffic or broad fleet dependency changes
without authorization. Keep this roadmap current, record unsuccessful
experiments and prioritize thin vertical slices.
