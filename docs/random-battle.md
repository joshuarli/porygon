# Gen 9 Random Battle singles

## Opening prior

The [generator and mechanics checks](qualification.md#native-differential-runs-and-random-battle)
cover the pinned donor's Random Battle rules, including no team
preview. This experiment uses its complete `gen9randombattle` teams
through `pikapro-teams` at bd86e07. It does not apply OU legality
or invent a roster by mixing individual sets. It covers the first
move request only. There are no matches or agent rankings in this test.

Generate 131072 whole teams from keys starting at 514457600.
Apply `splitmix64` to each key and pass the result as the donor's
Gen 5 team seed. Index the teams by the lead's Pokédex number.
Include potential Illusion leads under their final slot's number
as well. At the opening, the observer has its own registration,
the player's rendered event channel and private overlay, and the
public lead number. Reject previews or any other turn. For each
candidate, start the pinned simulator with the same own team,
the whole candidate team and a separate chance stream. Retain
only matches to the observed channel and overlay. This samples
possible openings without rewinding the actual opponent or using
the true battle seed.

Use 8192 draws starting at 517734400 with alternating observer seats.
For draw `i`, use keys `2i` and `2i+1` for own and rival teams and
`splitmix64(i XOR 0xc1a48e7dd6b5d331)` for chance. Reject repeated
sorted rosters across the bank and evaluation. Compare the empirical
lead-number prior with the matched sample shrunk toward that prior
with weight 16. With no match, the predictive distribution stays
at the prior and the opening counts as unsupported. Use registrations
only for scoring after constructing both forecasts.

Sum the squared errors for inclusion of each lead move, each lead
Tera type and each reserve number. Normalize by eight, two and ten
respectively so each loss is in [0,1]. The lead registration is
the prediction target even when disguised. Require at least 95% of
openings with a match and 90% with five or more. For moves and Tera
separately, require a positive mean loss reduction and evidence
above 40 for the 99-bet one-sided test at zero. The product for
bet `k` multiplies `1+(k/100)*reduction` over draws. Average over
`k=1..99`. Report reserve error as a diagnostic. No agent trial
can use the bank as an oracle for unsupported states.

```sh
cargo test --locked --offline --release -p porygon --example random
cargo build --locked --offline --release -p porygon --example random
target/release/examples/random prior > "$TMPDIR/prior.tsv" 2> "$TMPDIR/prior.report"
```

The command reports coverage, paired estimates and a fingerprint of
the implementation, lockfile, donor and ordered output. A failed gate
returns nonzero with the complete scores. Simulation errors produce
no score table.

### Opening calibration

**Both primary scores improved.** At 444173c there were 147456
distinct rosters. Of 2657418 lead-number candidates, 1477143 matched
the observations. There was a match on 8185/8192 openings and at
least five on 8165/8192. Keep all seven misses in the denominator.
Both primary evidence values exceeded 40. The paired standard errors
below are across draws.

| Target | Lead number loss | Conditioned loss | Reduction | SE |
| --- | ---: | ---: | ---: | ---: |
| Lead moves | 0.138188 | 0.122805 | 0.015383 | 0.000573 |
| Lead Tera | 0.249190 | 0.235467 | 0.013723 | 0.000698 |
| Reserves | 0.495352 | 0.496717 | −0.001364 | 0.000032 |

Two runs produced identical [individual scores](../probes/search/evidence/random/scores.tsv.gz)
and [reports](../probes/search/evidence/random/result.txt).
The narrower pool predicts the lead better but loses precision
on the unseen bench. This qualifies an opening experiment only.
Future decisions require new conditioning. The generator and
forecast use 64-bit keys. The bank and the test draws stay separate
from any live match or learning schedule.
