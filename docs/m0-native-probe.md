# M0: Gen 9 OU native donor probe

This is an executable bake-off slice, not a supported backend. The CLI uses
the donor's Gen 9 OU engine and validator, fixed authored six-member rosters,
and a small deterministic move-biased policy. It does not run on the ladder
or start a service. A regular run reports only its experimental receipts,
never a qualified battle count. Cargo compiles the donor source, not a
downloaded donor binary or an independently implemented Porygon engine.

## Reproduce

Use the fleet-admitted Rust toolchain. The observed x86-64 Linux GNU host
toolchain was rustc 1.102.0-nightly, commit
5b7b37aefcb5b2fba3c2392bc9065b9e4602d494, and Cargo commit c07ac2c4d.
The checked lock resolves only the pinned Pikapro Git repository; the
comparison feature adds native donor crates from that same revision. There
are no registry packages or npm/Python dependencies in the Rust probe.

~~~sh
export CARGO_HOME="$PWD/.probe-cache/cargo"
export CARGO_TARGET_DIR="$PWD/.probe-cache/target"
# One deliberate input-acquisition pass for the exact Git source in Cargo.lock:
cargo fetch --locked --manifest-path probes/pikapro/Cargo.toml
# All subsequent commands are offline:
cargo test --locked --offline --all-features --manifest-path probes/pikapro/Cargo.toml
cargo run --locked --offline --manifest-path probes/pikapro/Cargo.toml -- audit
~~~

The checkout-local cache is ignored. The Buildlib dev profile wraps the
native test and audit commands, assuming pre-admitted Cargo and the pinned
donor cache. To run it with an approved Buildlib XSH runner:

~~~sh
XSH_MODULE_PATH='' XSH_PREPARED_CACHE=off xsh /path/to/buildlib.xsh check dev --json
~~~

## Bounded paired native runs

`batch FIRST_SEED PAIRS WORKERS` runs both roster assignments for each seed and
replays each completed game with the same donor. The policy random streams
follow their rosters when seats swap. The runner accepts 1–32 pairs and 1–8
workers (at most one worker per pair), rejects seed overflow or non-decimal
inputs before work, and retains the existing per-game request cap.

~~~sh
cargo run --release --locked --offline --manifest-path probes/pikapro/Cargo.toml -- batch 4 8 1 >serial.receipt
cargo run --release --locked --offline --manifest-path probes/pikapro/Cargo.toml -- batch 4 8 4 >parallel.receipt
cmp serial.receipt parallel.receipt
~~~

Receipts are ordered by seed and roster assignment, independent of worker
count. A failed game or replay emits no partial receipt. The receipts are
experimental and report `qualified=0`: same-donor replay is not independently
verified mechanics, production-scale self-play, or a claim about policy strength.

## Evidence

The paired smoke run completed 16 experimental games on Linux x86-64 GNU,
using seeds 4–11 in both roster assignments. One and four workers produced
byte-identical optimized receipts (SHA-256
`cd1dda69c87a8b1e00f99d3e1da2fbfaf9f79db4266caa1f9893384e4ba25e97`).
The seed-overflow CLI control failed with empty stdout. Seven Rust tests and
all three Buildlib dev checks passed. This execution does not qualify Linux
musl, Apple Silicon, or the independent Showdown oracle.

Five native tests and both Buildlib checks passed. The Buildlib XSH runner
was the checksum-verified release 7e4ac4b5bb2befca002e2af178f3319c637d27a1
(runner ZIP SHA-256
e7ac82d06ef216b5498212bfa74534119ee139e87c37be4ce9de5250abda889b).
The runner's XSH target is musl, but the child Cargo target and the probe
binary in this receipt are x86-64 Linux GNU.

| Seed suffix (decimal) | Decisions | Turns | Terminal result |
| --- | ---: | ---: | --- |
| 4 | 74 | 30 | P2, all fainted |
| 9 | 64 | 25 | P2, all fainted |
| 37 | 57 | 24 | P1, all fainted |
| 105 | 72 | 30 | P1, all fainted |

Each case is a real donor battle and a separate same-donor replay from the
recorded canonical choices, with equal terminal result and rendered spectator
and both player channels. The replay fails on a truncated tape, stale
request, illegal choice or trailing choice. The legality test rejects
Garchomp's Spore without weakening the donor validator. The observation test
changes one unexposed foe item, positively verifies that the changed side's
own request differs, and checks the other side's own request, public events
and legal choices are equal both during preview and immediately after it.
The fork test also checks independent cloned branches from preview. This is
not broad hidden-information qualification (Illusion and trapping remain
open), snapshot/restore qualification, support evidence for all moves, or
a performance benchmark.

## Independent official replay: resolved

The pinned dependency that blocked this gate was `ts-chacha20@1.2.0` (and
the Showdown Git checkout itself): the owned npm index returned no
packument for either. The blocker was not in the lock, but in how the
install was run. `npm ci` with scripts enabled runs the package's
`postinstall` (`node node_modules/pokemon-showdown/build`), which falls
back to a fresh `npm ci` whenever `ts-chacha20` is unresolvable — the
exact failure the old note recorded. Installing with scripts disabled
first, then building explicitly, works: the owned index serves
`ts-chacha20 1.2.0` and `esbuild 0.25.12` (both integrity-verified against
the donor lock), `npm ci --offline` succeeds from cache alone, and
`node node_modules/pokemon-showdown/build` then transpiles the pinned
TypeScript into `dist/` with the locked esbuild, never touching the
network. `oracle.mjs` resolves `pokemon-showdown` relative to its own
location, so it must sit beside `node_modules`.

`probes/pikapro/scripts/provision-oracle.sh` encodes that sequence
(frozen `npm ci --ignore-scripts`, explicit build, helper copy, pin and
`dist/` checks). It installs into the git-ignored `.probe-cache/` and
vendors nothing. Node >= 22.18 is required.

With the provisioned oracle, all four audit seeds were executed against
the official Showdown commit
[7aa073fb2e466ad984fa24619312f87e42543a46](https://github.com/smogon/pokemon-showdown/tree/7aa073fb2e466ad984fa24619312f87e42543a46)
(tree 4c5179a0fd7ab997152641023848163a1b4d5f1e), as selected by this Pikapro
revision's [oracle lock](https://github.com/spedr/pikapro-engine/blob/bd86e0728a719207e564e6a3e05baf08c35d5f27/tools/showdown-oracle/package-lock.json)
(Git blob 5981f8897b39fa9a034422e929919f1e1d04348c), on 2026-12-20:
`scenario`, oracle, and `compare` all exited 0 for seeds 4, 9, 37 and
105, so the donor matched the independent oracle on mechanics, requests,
and all four projections for every fixture battle. A re-run of seed 4
produced a trace identical modulo `|t:|` wall-clock lines, confirming
the comparison is deterministic apart from timestamps.

~~~sh
cargo fetch --locked --manifest-path probes/pikapro/Cargo.toml
probes/pikapro/scripts/provision-oracle.sh
for seed in 4 9 37 105; do
  cargo run --locked --offline --features oracle --manifest-path probes/pikapro/Cargo.toml -- scenario $seed >scenario-$seed.json
  PIKAPRO_ORACLE_REQUESTS=1 node .probe-cache/showdown-oracle/oracle.mjs scenario-$seed.json >showdown-$seed.trace
  cargo run --locked --offline --features oracle --manifest-path probes/pikapro/Cargo.toml -- compare $seed showdown-$seed.trace
done
~~~

Require the oracle command itself to exit successfully (2 = choice
error, 3 = team rejected, 4 = Showdown threw). The scenario asks
Showdown to validate both teams before play. The Rust comparator reuses
the donor's normalization, reports the first mechanics divergence,
compares requests and checks all four projections. A supplied trace has
caller-provided provenance; matching one is not automatic certification.
The raw oracle trace has hidden info: treat it as trusted test output,
never agent input. This evidence covers the four authored fixtures on
macOS arm64 only; no native musl or Linux build of this comparison was
verified, and it is not a qualification claim for the donor.

## Donor and rights screen

| Candidate and source pin | Observed role and gap |
| --- | --- |
| [Pikapro bd86e072](https://github.com/spedr/pikapro-engine/tree/bd86e0728a719207e564e6a3e05baf08c35d5f27) | MIT code. Actual Rust engine, typed OU validator and protocol compiled here; compare against reference before choosing it. The donor supplies a generated dex and upstream notices, not independent rights to arbitrary datasets or assets. |
| [Pokémon Showdown 7aa073fb](https://github.com/smogon/pokemon-showdown/tree/7aa073fb2e466ad984fa24619312f87e42543a46) | MIT simulator code. The [differential matrix](qualification.md) uses this Node oracle offline. |
| [poke-engine bcf13823](https://github.com/pmariglia/poke-engine/tree/bcf13823abc162a608e187b26bbf683f759f385e) | MIT Rust. The [search probe](../probes/search/Cargo.toml) enables Tera at this pin, superseding the original f7b147f1 source screen. Preserve the [notice](../probes/search/LICENSE.poke-engine). Pikapro adjudicates games. See the [projection limits](projection.md). |
| [Foul Play 8f541f80](https://github.com/pmariglia/foul-play/tree/8f541f80f91f960603673796559f796b10ccf0fb) | GPL-3.0 Python opponent in a separate offline process. The [arena](arena.md) records actual play, adapter revisions and unresolved inference cases. It shares search code with the challenger. |
| [vgc-engine 250c98d2](https://github.com/colefoster/vgc-engine/tree/250c98d2d8b8976879d1a9373218cd53234970c0) | Rust workspace declares MIT or Apache-2.0. Review its [third-party notices](https://github.com/colefoster/vgc-engine/blob/250c98d2d8b8976879d1a9373218cd53234970c0/NOTICE) before reuse. [Core and branching checks](#vgc-engine) passed. The external golden comparison remains open. |
| [pkmn/engine 0d7a6e36](https://github.com/pkmn/engine/tree/0d7a6e3692fdb9a1b94f041069e7bb8c55cdde40) | MIT Zig. The [Gen 1 C layouts](#compact-gen-1-state) compiled for all three targets. The [Zig module](https://github.com/pkmn/engine/blob/0d7a6e3692fdb9a1b94f041069e7bb8c55cdde40/src/lib/pkmn.zig) exports Gen 1 and 2. No Gen 9 API at this pin. |
| [battler 2126bc4a](https://github.com/jackson-nestelroad/battler/tree/2126bc4a81b633a2362899441f881e9380adcf1e) | The [core](https://github.com/jackson-nestelroad/battler/blob/2126bc4a81b633a2362899441f881e9380adcf1e/battler/Cargo.toml#L8) and [data types](https://github.com/jackson-nestelroad/battler/blob/2126bc4a81b633a2362899441f881e9380adcf1e/battler-data/Cargo.toml#L8) declare MIT. [Four synthetic games](#battler) exercise the request boundary. Rights to the separate battle data remain unsettled. |

The two fixture sets are authored here for the probe. The search
evidence includes generated match archives and locally fitted models.
The Metamon [sample and weights](metamon.md) remain separate from
these artifacts. Leave donor notices with donor artifacts and resolve all
applicable notices, data provenance and redistribution rights before
shipping any compiled bundle. The probe is not published as a binary.

### Reproducing the source and notice inventory

Use the [backend matrix](qualification.md#format-and-backend-support)
for support decisions and the [mechanics inventory](qualification.md#counts-and-missing-events)
for exercised effects. Check the [projection limits](projection.md#interpretation-limits)
and [adapter counterexamples](arena.md#v11-and-taunt-on-the-last-affected-turn)
separately. A rule working in the reference engine does not certify
the projected search state.

* **Code.** Build the [native probe](#reproduce) with the pinned
  Pikapro revision and the [platform instructions](platforms.md).
  The [Pikapro license](../tools/LICENSE.pikapro) and
  [third-party notices](../tools/THIRD_PARTY_NOTICES.pikapro)
  reproduce both files from bd86e072. Sections 1–2 name the
  Showdown and poke-env sources. Section 3 covers the donor's
  Python extension. Keep its scope distinct from Porygon's Rust
  dependency graph. The [staging script](../probes/search/leaf/stage.sh)
  checks the poke-engine license before patching. The
  [external process instructions](arena.md#v5-development-baseline)
  use a separate pinned Foul Play checkout.
* **Game data.** The dex, machine-readable rules and generation
  inputs follow the [compiled donor revision](#compiled-dex-and-validation-rules).
  The oracle's package lock resolves Pokémon Showdown 0.11.11
  to 7aa073fb. The [provisioner](../probes/pikapro/scripts/provision-oracle.sh)
  builds its simulator locally. The search prior uses generated
  teams. The offline Foul Play bridge uses generated frequencies.
  The [human-source audit](intelligence-loop.md#human-replay-and-usage-sources)
  documents exclusions.
* **Weights and records.** The [imitation runs](intelligence-loop.md#learning-from-public-observations),
  [opening models](exchange.md) and [search guidance](paired-search.md)
  use local fits and synthetic battle records. Keep their source
  policy, training split and model fingerprint with each result.
  No separate downstream license is declared here. The external
  Metamon material has its own [audit](metamon.md).
* **Assets.** No sprites, sounds, artwork or client assets are
  inputs to the headless tests. No asset rights are inferred from
  engine licenses.

With `PIKAPRO` and `POKE_ENGINE` pointing at the source checkouts,
compare the files directly to the pinned Git objects.

```sh
git -C "$PIKAPRO" show bd86e0728a719207e564e6a3e05baf08c35d5f27:LICENSE | cmp - tools/LICENSE.pikapro
git -C "$PIKAPRO" show bd86e0728a719207e564e6a3e05baf08c35d5f27:THIRD_PARTY_NOTICES | cmp - tools/THIRD_PARTY_NOTICES.pikapro
git -C "$POKE_ENGINE" show bcf13823abc162a608e187b26bbf683f759f385e:LICENSE | cmp - probes/search/LICENSE.poke-engine
```

## Compiled dex and validation rules

Use the pinned donor's generator and the same provisioned oracle
directory as for battle replay. Keep both installed. The check
requires Git, Cargo, Rust, Node, jaq, ripgrep and shasum. The
[receipt](../probes/pikapro/fixtures/dex.sha256) used Node 26.14.0
and Rust 1.100.1 on macOS arm64.

```sh
probes/pikapro/scripts/check-dex.sh .work/tmp/showdown-oracle
```

The [script](../probes/pikapro/scripts/check-dex.sh) extracts a
private copy of the pinned generator and data crate. It uses the
donor's generator functions up to the output writer and emits the
four raw Rust tables twice. It skips the donor's formatting and
other output files. Both raw outputs must agree. It then compiles
the pinned and regenerated tables with legality enabled and compares
the [row exports](../probes/pikapro/scripts/dex.rs) byte for byte,
including the indexes, learned move sources and events. The Rust
debug representation is a check at this toolchain revision, not a
portable interchange encoding. Keep the generated source and data
under scratch. Only digests are committed.

| Dex | Species | Moves | Items | Abilities | Learnset entries |
| --- | ---: | ---: | ---: | ---: | ---: |
| Gen 9 | 1388 | 851 | 581 | 319 | 85505 |
| Champions | 1388 | 851 | 581 | 319 | 79192 |

The exports agreed over 10228606 bytes. All four append-only
ledgers matched. Name lookups returned the original row index for
every entry and every learned move resolved within its dex. The
six generated-table and two ledger tests passed. In a disposable
copy, changing Gen 9 Protect from 10 PP to 9 broke both the export
comparison and the override test. Champions is an override check
only. The check grants no battle support there.

The receipt binds the generator, 432 Showdown source files, 431
runtime files, ledgers, resolved rules, normalized entries and
generated output. The native validator transcribes its format
rules. Compare the [compiled Gen 9 OU preset](../probes/pikapro/examples/rules.rs)
to the resolved Showdown table, including the limits, ten flags,
three ordered team hooks, zero set hooks, all 33 ban keys and
sources, and four ordered tag rules. Both resolve the OHKO and
sleep-move clauses to explicit bans. The general OU validator
accepts team sizes one through six. The registered battle interface
requires six. Checksums bind the remaining rule entries. Behavioral
qualification still needs battle fixtures and differential replay.

## Alternate mechanics references

These checks use separate source directories outside the builds of
Porygon and its search probe. No dependencies, datasets or binaries
from these three projects ship with Porygon. Run the commands from
the Porygon root with `ref` set to the absolute path of an empty
scratch directory. Preserve the donor licenses and notices with each
source tree. The results qualify individual interfaces only. The
production backend and any fallback still require legal Gen 9 OU
workloads and an independent rules comparison.

### Compact Gen 1 state

Save the [pinned header](https://github.com/pkmn/engine/blob/0d7a6e3692fdb9a1b94f041069e7bb8c55cdde40/src/include/pkmn.h)
as `$ref/pkmn.h`. Its SHA-256 is
`0f72076fed6076498f19451379ce4616145fe2e9fb1aad4aad46b98caecd9f5c`.

```sh
for target in aarch64-macos x86_64-linux-musl aarch64-linux-musl
do
  zig cc -target "$target" -std=c11 -I"$ref" -Werror -c -o "$ref/$target.o" probes/references/gen1.c
  zig cc -target "$target" -std=c11 -I"$ref" -Werror -DPKMN_SHOWDOWN -c -o "$ref/$target-showdown.o" probes/references/gen1.c
done
```

Zig 0.17.1 compiled all six objects. The [assertions](../probes/references/gen1.c)
pin both function signatures, 216 bytes of shared immutable teams,
the mutable suffix at byte 216 (192 bytes with Showdown or 256 by
default) and 128 bytes of options. This checks the boundary at compile
time. The [library build](https://github.com/pkmn/engine/blob/0d7a6e3692fdb9a1b94f041069e7bb8c55cdde40/build.zig.zon)
requires at least 0.18.0-dev.1708+99ab0934a. No linked run, throughput
or cross-generation size comparison follows.

### VGC engine

Use 250c98d2d8b8976879d1a9373218cd53234970c0 under `$ref/vgc`.
For core tests the root manifests and lock, `crates/` and
`data/mods/` suffice. The [build script](https://github.com/colefoster/vgc-engine/blob/250c98d2d8b8976879d1a9373218cd53234970c0/crates/vgc-engine-data/build.rs)
reads an external dex. The [localdex 0.1.1 package](https://registry.npmjs.org/localdex/-/localdex-0.1.1.tgz)
matched the registry SHA-512 integrity field and had SHA-256
`af6c0d60799eac93bb3c2e1f9856966a594a9ca731ae718008464c517cb512bb`.
Extract it under `$ref/dex`, including `package/LICENSE` and
`package/NOTICE.md`. The latter attributes its tables to @pkmn/dex.
Keep the original game rights separate from code and data notices.

```sh
export VGC_DEX_DIR="$ref/dex/package/data" CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1
cargo test --manifest-path "$ref/vgc/Cargo.toml" --locked -p vgc-engine-core --lib
cargo test --manifest-path "$ref/vgc/Cargo.toml" --locked -p vgc-engine-core --lib --features chance,ps-rng
```

On macOS arm64 with rustc 1.100.1, 1359 passed and one was ignored
by default. With both features 1412 passed and two were ignored.
All 12 enabled [chance tests](https://github.com/colefoster/vgc-engine/blob/250c98d2d8b8976879d1a9373218cd53234970c0/crates/vgc-engine-core/src/chance.rs)
passed. They include unit mass on a switch, preservation of the parent,
child state hashes, the 16 confusion damage buckets and Tera timing.
The fang status/flinch test and solver comparison remain unverified.
The separate `vgc-engine-golden` library test could not compile with
this input set. Its replay dependency also embeds two monthly Smogon
tables (2026-08 and 2026-09) and a bring-four reveal file, all outside
the selected inputs. No comparative oracle result.

### Battler

Use the [0.10.0 published crate](https://static.crates.io/crates/battler/battler-0.10.0.crate),
SHA-256 `31c142721fe3bab14f8c56efcd36b1849af6b48c53834b62d059fa35b18074f2`.
Its release commit is 53d8bc76570036009363bb754c520d756f0675e8.
Every one of its 89 files under `src/` matched the corresponding Git
blob under `battler/src/` at 2126bc4a. Use the published lock.
Its library builds, but `cargo test --lib` cannot resolve the
workspace-only `battler_test_utils` in the published crate.

Extract the crate into a new `$ref/battle` directory. The following
separate workspace keeps the probe out of the production manifests.

```sh
crate="$ref/battle/battler-0.10.0"
printf '%s\n' '[workspace]' 'members = ["battler-0.10.0"]' 'resolver = "2"' > "$ref/battle/Cargo.toml"
cp "$crate/Cargo.lock" "$ref/battle/"
cp probes/references/battler.rs "$crate/reference.rs"
printf '\n[[example]]\nname = "reference"\npath = "reference.rs"\n' >> "$crate/Cargo.toml"
cargo +nightly-2026-11-16 run --manifest-path "$crate/Cargo.toml" --locked --example reference
```

The [fixture](../probes/references/battler.rs) supplies a synthetic
species, move and data store with team validation enabled. The four
seed-37 singles games completed in two turns each on macOS arm64.
An illegal slot was rejected, the pending opponent request stayed
unchanged after submission, and play waited for both choices.
In each seating, reversing submission order reproduced all 35 log
entries. The faster side won from either seat. There is no real
roster, hidden-set model or OU coverage in this test.
