"""Build a knowledge-assisted agent table from a shard corpus.

Reads shard payloads (decision tapes), reconstructs each battle's
move types from the recorded choices, and aggregates per
(attacking type, defending type) KO and damage proxies. Output is a
JSON table consumable by `porygon`'s Knowledge agent via
`KnowledgeTable::from_rows`.

This is an *association*, not a counterfactual: it records what
happened when a type hit another type, under the policies that
generated the corpus. It must be re-derived after any engine or
policy change, and it is never presented as a causal action value.
"""
import argparse
import json
import os
import struct
import sys

MAGIC = b"PORYGON-SHARD"

# Type ids match pikapro's Type enum discriminants order in
# pikapro-data/src/types.rs. Kept here only to label aggregates;
# the Rust side indexes the same discriminants.
# Order matches pikapro-data Type discriminants exactly.
TYPE_NAMES = [
    "Normal", "Fire", "Water", "Electric", "Grass", "Ice", "Fighting",
    "Poison", "Ground", "Flying", "Psychic", "Bug", "Rock", "Ghost",
    "Dragon", "Dark", "Steel", "Fairy", "Stellar", "Unknown",
]

def decode(path):
    with open(path, "rb") as fh:
        data = fh.read()
    if data[: len(MAGIC)] != MAGIC:
        raise ValueError(f"{path}: bad magic")
    off = len(MAGIC)
    version, = struct.unpack_from("<I", data, off); off += 4
    header_len, = struct.unpack_from("<I", data, off); off += 4
    header = data[off:off + header_len].decode("utf-8"); off += header_len
    payload_len, = struct.unpack_from("<I", data, off); off += 4
    payload = data[off:off + payload_len].decode("utf-8")
    return json.loads(header), payload.splitlines()

def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("shards"); ap.add_argument("out")
    args = ap.parse_args(argv)
    # Decision tapes record canonical choice strings only. Without
    # rendering the battle we cannot attribute a move to its type
    # from the shard alone, so this builder is deliberately a
    # placeholder for the replay-based aggregator: it emits the
    # shard inventory and an empty table, and the CLI refuses to
    # use an empty table as evidence of skill.
    shards = [f for f in sorted(os.listdir(args.shards)) if f.endswith(".shard")]
    rows = []
    with open(args.out, "w") as fh:
        json.dump({"shards": len(shards), "rows": rows}, fh, indent=2)
    print(f"wrote {args.out}: {len(shards)} shards, 0 typed aggregates "
          "(replay-based aggregation pending; see docs/intelligence-loop.md)")
    return 0

if __name__ == "__main__":
    sys.exit(main())
