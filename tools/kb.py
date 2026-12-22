# Knowledgebase: build from shards, query aggregates.

import argparse
import contextlib
import hashlib
import json
import os
import re
import sqlite3
import struct
import sys

if __package__:
    from . import opening_catalog
else:
    import opening_catalog

MAGIC = b"PORYGON-SHARD"
MAX_RECORD = 32 << 20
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
CREATE TABLE IF NOT EXISTS shard_receipts (
    match_id TEXT PRIMARY KEY REFERENCES shards(match_id),
    sha256 TEXT NOT NULL
);
"""

def checksum(data):
    result = 0x811C9DC5
    for byte in data:
        result = ((result ^ byte) * 0x01000193) & 0xFFFFFFFF
    return result


def decode(path):
    with open(path, "rb") as fh:
        data = fh.read(MAX_RECORD + 1)
    if len(data) > MAX_RECORD or len(data) < len(MAGIC) + 16 or not data.startswith(MAGIC):
        raise ValueError(f"{path}: invalid shard frame")
    version, header_len = struct.unpack_from("<II", data, len(MAGIC))
    if version != 1:
        raise ValueError(f"{path}: codec {version}")
    start = len(MAGIC) + 8
    end = start + header_len
    if end + 8 > len(data):
        raise ValueError(f"{path}: truncated header")
    payload_len, = struct.unpack_from("<I", data, end)
    if end + 8 + payload_len != len(data):
        raise ValueError(f"{path}: payload length mismatch")
    header = data[start:end]
    payload = data[end + 4:-4]
    stored, = struct.unpack_from("<I", data, len(data) - 4)
    if checksum(header + payload) != stored:
        raise ValueError(f"{path}: checksum mismatch")
    meta = json.loads(header.decode("utf-8"))
    if (not isinstance(meta, dict) or meta.get("format") != "gen9ou"
            or any(type(meta.get(k)) is not int or meta[k] != 1 for k in ("contract", "codec"))
            or any(type(meta.get(k)) is not int or not 0 <= meta[k] <= limit
                   for k, limit in (("turns", 65535), ("seed", 2**63 - 1), ("decisions", 2**32 - 1)))
            or any(not isinstance(meta.get(k), str) or not re.fullmatch("[0-9a-f]{64}", meta[k])
                   for k in ("match_id", "manifest_hash"))
            or type(meta.get("swapped")) is not bool or meta.get("outcome") not in ("p1", "p2", "draw")):
        raise ValueError(f"{path}: invalid inventory metadata")
    decisions = []
    rows = payload.decode("utf-8").split("\n")
    if rows[-1] or len(rows) - 1 != meta["decisions"]:
        raise ValueError(f"{path}: inconsistent decision count")
    for line in rows[:-1]:
        fields = line.split("\t")
        if len(fields) != 3:
            raise ValueError(f"{path}: invalid decision fields")
        req, side, choice = fields
        if (not re.fullmatch("[0-9]{1,10}", req) or int(req) >= 2**32
                or side not in ("p1", "p2") or not choice):
            raise ValueError(f"{path}: invalid decision")
        decisions.append((meta["match_id"], int(req), side, choice))
    record = (meta["match_id"], meta["manifest_hash"], meta["seed"], int(meta["swapped"]),
              meta["outcome"], meta["turns"], len(decisions))
    return record, decisions, hashlib.sha256(data).hexdigest()


def merge(conn, path):
    record, decisions, digest = decode(path)
    match_id = record[0]
    prior = conn.execute("SELECT * FROM shards WHERE match_id=?", (match_id,)).fetchone()
    if prior is not None:
        receipt = conn.execute("SELECT sha256 FROM shard_receipts WHERE match_id=?", (match_id,)).fetchone()
        if receipt is None:
            raise ValueError(f"{path}: missing original receipt for {match_id}, rebuild in a new database")
        if prior != record or receipt != (digest,):
            raise ValueError(f"{path}: conflicting record for {match_id}")
        existing = conn.execute(
            "SELECT * FROM decisions WHERE match_id=? ORDER BY request,side", (match_id,)
        )
        if list(existing) != sorted(decisions):
            raise ValueError(f"{path}: conflicting decisions for {match_id}")
        return 0
    conn.execute("INSERT INTO shards VALUES (?,?,?,?,?,?,?)", record)
    conn.executemany("INSERT INTO decisions VALUES (?,?,?,?)", decisions)
    conn.execute("INSERT INTO shard_receipts VALUES (?,?)", (match_id, digest))
    return 1


def build(shard_dir: str, db_path: str) -> int:
    names = sorted(os.listdir(shard_dir))
    if any(name.endswith(".pblock") for name in names):
        raise ValueError("Standalone inventory excludes compressed blocks. Use catalog for heuristic Sets blocks.")
    with contextlib.closing(sqlite3.connect(db_path)) as conn, conn:
        conn.execute("PRAGMA foreign_keys = ON")
        conn.executescript("BEGIN IMMEDIATE;\n" + SCHEMA)
        return sum(merge(conn, os.path.join(shard_dir, name)) for name in names if name.endswith(".shard"))


def query(db_path, sql):
    with contextlib.closing(sqlite3.connect(db_path)) as conn:
        return conn.execute(sql).fetchall()

def main(argv=None):
    ap = argparse.ArgumentParser(
        description="Inspect experimental archives. Use catalog for compressed heuristic Sets blocks.",
        epilog="Example: python3 tools/kb.py catalog games 1000 128 openings.db",
    )
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser(
        "build",
        help="Merge standalone shards and reject conflicts",
        description="Index unseen standalone shards up to 32 MiB each in one transaction. "
                    "Verify repeated records against their original bytes and stored decisions.",
        epilog="Example: python3 tools/kb.py build games matches.db --json",
    )
    b.add_argument("shards", help="Directory of standalone .shard files")
    b.add_argument("db", help="Path to a new or existing inventory")
    b.add_argument("--json", action="store_true", help="Print the database path and number of new matches as JSON")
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
        except (ValueError, OSError, sqlite3.Error) as error:
            ap.error(str(error))
        if args.json:
            print(json.dumps({"db": args.db, "indexed": indexed}))
        else:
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
