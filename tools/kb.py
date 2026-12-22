# Knowledgebase: build from shards, query aggregates.

import argparse
import json
import os
import sqlite3
import struct
import sys

if __package__:
    from . import opening_catalog
else:
    import opening_catalog

MAGIC = b"PORYGON-SHARD"
SCHEMA = """
CREATE TABLE IF NOT EXISTS shards (
    match_id TEXT PRIMARY KEY,
    manifest_hash TEXT NOT NULL,
    seed INTEGER NOT NULL,
    swapped INTEGER NOT NULL,
    outcome TEXT NOT NULL,
    turns INTEGER NOT NULL,
    decisions INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS decisions (
    match_id TEXT NOT NULL,
    request INTEGER NOT NULL,
    side TEXT NOT NULL,
    choice TEXT NOT NULL,
    PRIMARY KEY (match_id, request, side)
);
CREATE INDEX IF NOT EXISTS idx_decisions_choice ON decisions(choice);
"""

def decode(path):
    with open(path, "rb") as fh:
        data = fh.read()
    if len(data) < len(MAGIC) + 12 + 4 or data[: len(MAGIC)] != MAGIC:
        raise ValueError(f"{path}: bad magic")
    off = len(MAGIC)
    version, = struct.unpack_from("<I", data, off); off += 4
    if version != 1:
        raise ValueError(f"{path}: codec {version}")
    header_len, = struct.unpack_from("<I", data, off); off += 4
    header = data[off:off + header_len].decode("utf-8"); off += header_len
    payload_len, = struct.unpack_from("<I", data, off); off += 4
    payload = data[off:off + payload_len].decode("utf-8"); off += payload_len
    stored, = struct.unpack_from("<I", data, off)
    h = 0x811C9DC5
    for b in header.encode() + payload.encode():
        h ^= b
        h = (h * 0x01000193) & 0xFFFFFFFF
    if h != stored:
        raise ValueError(f"{path}: checksum mismatch")
    meta = json.loads(header)
    decisions = []
    for line in payload.splitlines():
        if not line:
            continue
        req, side, choice = line.split("\t")
        decisions.append((meta["match_id"], int(req), side, choice))
    return meta, decisions

def build(shard_dir: str, db_path: str) -> int:
    names = sorted(os.listdir(shard_dir))
    if any(name.endswith(".pblock") for name in names):
        raise ValueError("Legacy inventory requires standalone shards. Use catalog for heuristic Sets blocks.")
    conn = sqlite3.connect(db_path)
    conn.executescript(SCHEMA)
    n = 0
    for name in names:
        if not name.endswith(".shard"):
            continue
        meta, decisions = decode(os.path.join(shard_dir, name))
        conn.execute(
            "INSERT OR REPLACE INTO shards VALUES (?,?,?,?,?,?,?)",
            (meta["match_id"], meta["manifest_hash"], meta["seed"], int(meta["swapped"]),
             meta["outcome"], meta["turns"], len(decisions)),
        )
        conn.executemany("INSERT OR REPLACE INTO decisions VALUES (?,?,?,?)", decisions)
        n += 1
    conn.commit()
    conn.close()
    return n

def query(db_path, sql):
    conn = sqlite3.connect(db_path)
    rows = conn.execute(sql).fetchall()
    conn.close()
    return rows

def main(argv=None):
    ap = argparse.ArgumentParser(
        description="Inspect experimental archives. Use catalog for compressed heuristic Sets blocks.",
        epilog="Example: python3 tools/kb.py catalog games 1000 128 openings.db",
    )
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build"); b.add_argument("shards"); b.add_argument("db")
    q = sub.add_parser("query"); q.add_argument("db"); q.add_argument("sql")
    s = sub.add_parser("stats"); s.add_argument("db")
    opening_catalog.commands(sub)
    args = ap.parse_args(argv)
    if hasattr(args, "handler"):
        try:
            args.handler(args)
        except (ValueError, OSError, sqlite3.Error) as error:
            ap.error(str(error))
    elif args.cmd == "build":
        try:
            indexed = build(args.shards, args.db)
        except ValueError as error:
            ap.error(str(error))
        print(f"indexed {indexed} shards into {args.db}")
    elif args.cmd == "query":
        for row in query(args.db, args.sql):
            print(" | ".join(str(c) for c in row))
    else:
        for row in query(args.db, "SELECT outcome, COUNT(*) FROM shards GROUP BY outcome ORDER BY outcome"):
            print(f"{row[0]}: {row[1]}")
        total = query(args.db, "SELECT COALESCE(SUM(turns),0), COUNT(*) FROM shards")[0]
        print(f"total turns: {total[0]} across {total[1]} shards")
        print("top choices:")
        for row in query(args.db, "SELECT choice, COUNT(*) c FROM decisions GROUP BY choice ORDER BY c DESC LIMIT 10"):
            print(f"  {row[0]}: {row[1]}")
    return 0

if __name__ == "__main__":
    sys.exit(main())
