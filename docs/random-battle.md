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
