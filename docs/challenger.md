# A single competitive and transfer policy

Freeze `reserve-visits:10`. Use Paced Visits with two 5 ms samples
and ten fixed batches, the original 4096-team prior and the usual
forced-action shortcut. At any unsupported decision fall back to
[Lead48](exchange.md#replicated-transfer-results). An absent displayed
species makes the projection unsupported before sampling. Lead48 uses
its own lead head at preview and Exchange48 afterwards. No knowledge
of the actual opposing set, future moves or population enters the policy.
The competitive and native tests use the same selector in the same
release executable. The internal arena modules for Lead48 and Simple
are now shared with the probe. Their crate visibility changes the
driver fingerprint. Preserve the v10 Python adapter and its prior.

## Qualification plan

Reserve all rosters before measuring the challenger. Exclude the
[earlier native panels](exchange.md#roster-overlap-and-replacement-panels),
the search screens through [prior expansion](reconstruction.md)
and [joint root](joint-search.md) smoke, calibration and four reserved
test windows. Compare sorted species **as displayed** across these
sets. The [audit](../probes/search/evidence/champion/reservations.txt)
reserved 545840 new rosters against 4336487 earlier ones. Two fresh
panels test Sets, Uniform, and [interleaved teams](exchange.md#structural-replication-protocol)
against Simple then Duel. Fail on any missing battle or invalid replay.
No replacement after reservation. Use a single family of 38 comparisons
at 95% one-sided confidence, with 99-bet threshold 760.

* Against frozen v10 calibrate spending at 770048000 with 256 pairs.
  Reserve another 256 at 773324800 if confirmation is needed. Exclude
  both calibration ranges regardless of use. Require 5% actual process
  CPU matching and the arena's unchanged 250 ms wall ceiling for our
  decisions and CPU ceiling for v10. Run 1024 pairs at each of
  776601600 and 779878400 in 32-pair blocks. Require each window's
  simultaneous lower score bound above 35% and matched CPU. Use the
  five-bin histogram of paired scores after mapping [0,1] to [−1,1]
  and transform the bound back.
* For each native panel require positive paired gains over epoch 64
  and Student32 in **every** cell. Also compare with standalone Lead48
  as the search ablation. Treat its twelve comparisons as attribution
  endpoints in the same family. Native controls spend different CPU.
  They establish population transfer at bounded work, without a claim
  of equal CPU against those native policies. The challenger has a
  250 ms process CPU ceiling per call here, with wall maxima reported
  separately. These runs cannot establish deadline compliance.
* Each cell has 64 blocks, 32 pairs per block on Sets and 512 elsewhere.
  Begin at 783155200 for panel A and 786432000 for B. Offset each cell
  by 131072. Take 2048 disjoint valid pairs in one 16384-attempt window
  on Sets. Otherwise use four such windows at stride 32768, taking
  8192 per window. Skip invalid compositions and prior overlaps only
  in preflight. The [schedule](../probes/search/evidence/champion/schedule.tsv.gz)
  contains all 270336 native pairs plus 24 smoke pairs beginning at
  766771200. All four actors use each pair in both seats, for 2162688
  trial games. Award half credit for draws.

## Reproduction

```sh
cargo build --release --locked --offline -p porygon --example transfer
cargo build --release --locked --offline --manifest-path probes/search/Cargo.toml \
  --target-dir target/search --bin porygon-search
engine=target/search/release/porygon-search
plan="$TMPDIR/schedule.tsv"
target/release/examples/transfer qualification "$plan"
gzip -dc probes/search/evidence/champion/schedule.tsv.gz | cmp - "$plan"
"$engine" population play "$plan" 0 > 000.tsv
```

Collect one file per block with the zero-padded three-digit index.
Use 0–5 for smoke, 6–773 for the trial. Then run
`"$engine" population verify "$plan" trial DIRECTORY`.
The checker regenerates both sides, executes every saved choice
against the opponent and replays each game. It regenerates the three
control games per seat. A game using no search must have exactly the
same tape and outcome as Lead48. Each row contains seed, challenger
seat, four half-point scores, work, actions and a digest of the four
encoded shards and row prefix. Work lists total and maximum decision
CPU ns, maximum wall ns, searched calls, fallbacks, samples and iterations.
The letter A stands for the first displayed option, B for the second
and so on. At preview this indexes the lead with the remaining slots
in registration order. Include every call, even forced moves and
refusals. The verifier checks the clocks' internal consistency. Actual
elapsed times and donor sampling cannot be reconstructed from actions.

The [smoke archive](../probes/search/evidence/champion/smoke.tar.gz)
contains two runs on the same smoke schedule. Both replayed all
192 games. The [first build](../probes/search/evidence/champion/first-smoke.txt)
compiled separate copies of Simple and Lead48. After sharing both
modules and strengthening work and identity checks, the [frozen
build](../probes/search/evidence/champion/smoke.txt) again searched
in all 16 Sets games, one Uniform game and two hybrid games.
The latter binary SHA-256 was
`a1b1a80f64223daa13af5399a0b69c9570943e7c8aa88f0fd25185f3eab95c1f`.
Use the `smoke` subdirectory and pass `smoke` in place of `trial`
when verifying its actions. The earlier `first-smoke` directory
records the superseded binary. Its identity intentionally differs.

### External receipts

Use release revision 691762f for the challenger. Use the
[v10 environment](arena.md#matched-v10-development-baseline),
including the same prior and hit-roll helper. Use fresh output directories.
For calibration use eight blocks named x00-reserve to x07-reserve.
The optional second calibration uses y and the two score windows use
a and b. For each zero-based block b use its window start plus 32b.

```sh
PORYGON_SEARCH=reserve-visits:10 "$engine" projection "v10:$PRIOR" 5 250 \
    770048000 32 x00-reserve 2> x00-reserve.log
porygon verify x00-reserve
awk 'BEGIN{OFS="\t";print "seed","seat","winner","native_ns","rival_us"} /^projection_cpu_ns /{cpu+=$2} / turns native_wall_us=/{split($7,t,"=");print $1,$2,tolower($3),cpu,t[2];cpu=0}' x00-reserve.log > x00-reserve/cpu.tsv
```

Run `transfer challenger-cal DIRECTORY`, `transfer challenger-confirm DIRECTORY`
or `transfer challenger DIRECTORY` on the completed blocks. The checker
pins both player identities and the driver, verifies seat scores
against the shards and checks every receipt's seed, seat and winner.
Run the verifier on every block too. Count all native calls, including
retries. Keep the Foul Play microsecond records distinct from native
nanoseconds. Calibration scores cannot qualify the challenger.

### External calibration

The first 256 pairs missed CPU matching. The single reserved repeat
cleared it under the original budget. Retain both draws and advance
the unchanged 691762f policy to the two score windows in the plan.
Use two workers for both calibration and trial, rotating a and b
by block. The [first ledger](../probes/search/evidence/champion/calibration.tsv)
and [second ledger](../probes/search/evidence/champion/confirmation.tsv)
cover 1024 replayed games on the shared M5 Max. The largest process
RSS was 88309760 bytes. No calibration score counts towards Silver.

| Window | Native CPU s | V10 CPU s | Difference | Checker |
| --- | ---: | ---: | ---: | --- |
| [x](../probes/search/evidence/champion/calibration.tar.gz) | 325.171 | 344.414 | −5.59% | [Failed](../probes/search/evidence/champion/calibration.txt) |
| [y](../probes/search/evidence/champion/confirmation.tar.gz) | 354.433 | 366.317 | −3.24% | [Passed](../probes/search/evidence/champion/confirmation.txt) |

## External gate

The frozen 691762f executable cleared both external comparisons and
both CPU gates against v10. The combined score of 1954/4096 (47.71%)
is descriptive. The two separate one-sided bounds clear 35%. Neither
establishes parity. The [checker](../probes/search/evidence/champion/paired.txt)
reports each draw's two-seat score histogram and unrounded clocks.

| First draw | Score | Lower | Native CPU s | Rival CPU s | Difference |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 776601600 | 974/2048 (47.56%) | 43.50% | 1354.408 | 1409.300 | −3.89% |
| 779878400 | 980/2048 (47.85%) | 43.76% | 1331.157 | 1384.013 | −3.82% |

The [64 blocks](../probes/search/evidence/champion/paired.tar.gz)
replayed on extraction and [agreed with Showdown](qualification.md#silver-challenger-differential).
The [ledger](../probes/search/evidence/champion/paired.tsv) counts
112297 native calls, 106348 searches, 2577 fallbacks, 531689 samples
and 2341826000 donor iterations. The 233 warning lines include five
protocol warnings across four games. Two workers on the shared M5 Max
took 2818.71 s elapsed and 5561.19 CPU s, with 90505216 bytes peak
process RSS. Extract the archive to a new directory and run
`transfer challenger DIRECTORY`. Both the frozen and current checker
produced identical reports.
