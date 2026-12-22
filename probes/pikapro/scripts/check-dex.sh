#!/bin/sh
set -eu
usage='Usage: probes/pikapro/scripts/check-dex.sh ORACLE_DIR
Compare the pinned generated dexes, ID ledgers, learnsets and Gen 9 OU rules with Showdown.
Provision ORACLE_DIR with probes/pikapro/scripts/provision-oracle.sh first.
Example: probes/pikapro/scripts/check-dex.sh .work/tmp/showdown-oracle'
case ${1:-} in -h|--help) printf '%s\n' "$usage"; exit 0 ;; esac
if test "$#" != 1; then printf '%s\n' "$usage" >&2; exit 2; fi
oracle=$(cd "$1" && pwd)
root=$(git rev-parse --show-toplevel)
cd "$root"
git check-ignore -q .work/tmp/
export TMPDIR="$root/.work/tmp" LC_ALL=C
mkdir -p "$TMPDIR"
work=$(mktemp -d "$TMPDIR/dex.XXXXXXXX")
printf 'Scratch: %s\n' "$work" >&2
donor=bd86e0728a719207e564e6a3e05baf08c35d5f27
ps=7aa073fb2e466ad984fa24619312f87e42543a46
cargo metadata --offline --locked --format-version 1 --manifest-path probes/pikapro/Cargo.toml \
    --filter-platform "$(rustc --print host-tuple)" >"$work/meta.json"
manifest=$(jaq -er '.packages[] | select(.name=="pikapro-data") | .manifest_path' "$work/meta.json")
repo=${manifest%/crates/pikapro-data/Cargo.toml}
test "$(git -C "$repo" rev-parse HEAD)" = "$donor"
git -C "$repo" archive "$donor" crates/pikapro-data tools/datagen tools/showdown-oracle/validator.mjs >"$work/input.tar"
tar -xf "$work/input.tar" -C "$work"
cmp "$oracle/validator.mjs" "$work/tools/showdown-oracle/validator.mjs"
installed=$(jaq -er '.packages["node_modules/pokemon-showdown"].resolved' "$oracle/node_modules/.package-lock.json")
test "${installed##*#}" = "$ps"
ln -s "$oracle/node_modules" "$work/tools/showdown-oracle/node_modules"
(
    cd "$oracle/node_modules/pokemon-showdown"
    hash_files() {
        output=$1
        shift
        rg --files --hidden --no-ignore "$@" >"$work/files"
        sort "$work/files" >"$work/sorted"
        while IFS= read -r file; do printf '%s\0' "$file"; done <"$work/sorted" >"$work/paths"
        xargs -0 shasum -a256 <"$work/paths" >"$work/$output"
    }
    hash_files showdown config data lib sim -g '*.ts' -g '*.json'
    hash_files runtime dist/config dist/data dist/lib dist/sim -g '*.js' -g '*.json'
)
cargo run --offline --locked -p porygon-pikapro-probe --example rules >"$work/native"
node "$oracle/validator.mjs" --rules gen9ou >"$work/resolved.json"
node - "$oracle/node_modules/pokemon-showdown" >"$work/hooks" <<'JS'
const {Dex} = require(process.argv[2]);
const table = Dex.formats.getRuleTable(Dex.formats.get('gen9ou'));
for (const id of table.keys()) {
    const rule = Dex.formats.get(id);
    for (const name of ['onValidateTeam','onValidateSet']) {
        if (rule[name]) console.log(name + '\t' + id);
    }
}
JS
cd "$work"
cat >resolved.jaq <<'JAQ'
    select(.valueRules==[["evlimit","Auto"]] and (.complexBans|length)==0 and (.complexTeamBans|length)==0)
    | [.name,.mod,.minTeamSize,.maxTeamSize,.pickedTeamSize,.minLevel,.maxLevel,.defaultLevel,
       .adjustLevel,.adjustLevelDown,.evLimit,.minSourceGen,.maxMoveCount],
      (.rules|map(.[0]) as $keys
       | ["obtainablemoves","obtainableabilities","obtainableformes","obtainablemisc",
          "teampreview","endlessbattleclause","speciesclause","itemclause","sleepclausemod","terastalclause"][]
       | . as $id | [$id,($keys|index($id)!=null)])
JAQ
jaq -er --to tsv -f resolved.jaq resolved.json >rules
cat hooks >>rules
jaq -er --to tsv '(.rules[] | select(.[0] | test("^[-+*]"))),.tagRules[]' resolved.json >>rules
cmp native rules
awk '/^const outputs = / {found=1; exit} {print} END {if(!found) exit 1}' tools/datagen/datagen.mjs >tools/datagen/tables.mjs
cat >>tools/datagen/tables.mjs <<'JS'
for (const [kind,ids] of Object.entries(IDS)) {
    if (readFileSync(ledgerPath(kind),'utf8') !== ledgerText(kind,ids)) throw Error('ledger drift: ' + kind);
}
const tables = [
    ['gen9',genGen9()], ['champions',genChampions()], ['legality/gen9',genLegalityGen9(LEGALITY.gen9)],
    ['legality/champions',genLegalityChampions(LEGALITY.champions,LEGALITY.gen9)],
];
for (const [path,bytes] of tables) writeFileSync(join(root,'crates/pikapro-data/src',path+'.rs'),bytes);
JS
data=crates/pikapro-data
compile_tables() {
    rustc --crate-name pikapro_data --crate-type rlib --edition=2024 --cfg 'feature="legality"' "$data/src/lib.rs"
    rustc --edition=2024 --extern pikapro_data=libpikapro_data.rlib "$root/probes/pikapro/scripts/dex.rs" -o export-dex
    ./export-dex >"$1"
}
compile_tables pinned
for suite in generated id_ledger; do
    rustc --edition=2024 --extern pikapro_data=libpikapro_data.rlib --test "$data/tests/$suite.rs" -o suite
    ./suite --test-threads=1 >&2
done
for pass in one two; do
    node tools/datagen/tables.mjs >&2
    shasum -a256 "$data/src/gen9.rs" "$data/src/champions.rs" "$data/src/legality/gen9.rs" \
        "$data/src/legality/champions.rs" >"$pass"
done
cmp one two
compile_tables regenerated
cmp pinned regenerated
shasum -a256 crates/pikapro-data/src/ids/*.txt >ledgers
shasum -a256 tools/datagen/datagen.mjs tools/datagen/tables.mjs tools/showdown-oracle/validator.mjs \
    showdown runtime ledgers resolved.json rules one regenerated >receipt
diff -u "$root/probes/pikapro/fixtures/dex.sha256" receipt
cat receipt
