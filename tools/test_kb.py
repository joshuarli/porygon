import contextlib
import io
import json
import sqlite3
import struct
import tarfile
import tempfile
import unittest
from pathlib import Path

import kb


class InventoryTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.inputs = root / "games"
        self.inputs.mkdir()
        self.db = root / "matches.db"
        archive = Path(__file__).parents[1] / "probes/search/evidence/deadlines/smoke.tar.gz"
        with tarfile.open(archive) as source:
            self.records = [source.extractfile(member).read() for member in source if member.name.endswith(".shard")]
        self.assertEqual(len(self.records), 8)

    def load(self):
        return kb.build(self.inputs, self.db)

    def rows(self):
        with contextlib.closing(sqlite3.connect(self.db)) as db:
            return list(db.iterdump())

    def test_reordered_and_repeated_shards_are_idempotent(self):
        for index, record in enumerate(self.records):
            (self.inputs / f"{index}.shard").write_bytes(record)
        (self.inputs / "copy.shard").write_bytes(self.records[0])
        self.assertEqual(self.load(), 8)
        before = self.rows()
        (self.inputs / "0.shard").rename(self.inputs / "last.shard")
        self.assertEqual(self.load(), 0)
        self.assertEqual(self.rows(), before)
        self.assertEqual(kb.query(self.db, "SELECT COUNT(*) FROM decisions"), [(422,)])

    def test_conflicting_receipt_rolls_back_other_additions_and_preserves_history(self):
        first = self.inputs / "only.shard"
        first.write_bytes(self.records[0])
        self.assertEqual(self.load(), 1)
        first.unlink()
        with contextlib.closing(sqlite3.connect(self.db)) as db, db:
            db.execute("UPDATE decisions SET choice='corrupt'")
        before = self.rows()
        (self.inputs / "a.shard").write_bytes(self.records[1])
        (self.inputs / "b.shard").write_bytes(self.records[0])
        with self.assertRaisesRegex(ValueError, "conflict"):
            self.load()
        self.assertEqual(self.rows(), before)

    def test_conflicting_raw_record_with_same_id_is_rejected(self):
        record = self.records[0]
        (self.inputs / "a.shard").write_bytes(record)
        self.load()
        before = self.rows()
        start = len(kb.MAGIC) + 8
        size, = struct.unpack_from("<I", record, start - 4)
        header = record[start:start + size]
        payload = record[start + size + 4:-4]
        choice = payload.splitlines()[0].split(b"\t")[-1]
        different = b"switch 3" if choice != b"switch 3" else b"switch 4"
        changed = payload.replace(choice, different, 1)
        (self.inputs / "b.shard").write_bytes(
            record[:start + size] + struct.pack("<I", len(changed)) + changed
            + struct.pack("<I", kb.checksum(header + changed))
        )
        with self.assertRaisesRegex(ValueError, "conflicting record"):
            self.load()
        self.assertEqual(self.rows(), before)

    def test_missing_original_receipt_requires_a_rebuild_without_mutating_old_tables(self):
        (self.inputs / "a.shard").write_bytes(self.records[0])
        self.load()
        with contextlib.closing(sqlite3.connect(self.db)) as db, db:
            db.execute("DROP TABLE shard_receipts")
        before = self.rows()
        with self.assertRaisesRegex(ValueError, "rebuild"):
            self.load()
        self.assertEqual(self.rows(), before)

    def test_mismatched_fingerprint_is_not_replaced(self):
        first = self.inputs / "a.shard"
        first.write_bytes(self.records[0])
        self.load()
        before = self.rows()
        with contextlib.closing(sqlite3.connect(self.db)) as db, db:
            db.execute("UPDATE shard_receipts SET sha256=?", ("0" * 64,))
        with self.assertRaisesRegex(ValueError, "conflict"):
            self.load()
        self.assertNotEqual(self.rows(), before)
        self.assertEqual(kb.query(self.db, "SELECT sha256 FROM shard_receipts"), [("0" * 64,)])

    def test_truncated_or_extended_frames_never_partially_commit(self):
        a = self.inputs / "a.shard"
        b = self.inputs / "b.shard"
        a.write_bytes(self.records[0])
        self.load()
        before = self.rows()
        a.write_bytes(self.records[1])
        record = self.records[2]
        for data in [record[:20], record[:50], record[:-2], record + b"extra", record[:-1] + bytes([record[-1] ^ 1])]:
            with self.subTest(size=len(data)):
                b.write_bytes(data)
                with self.assertRaises(ValueError):
                    self.load()
                self.assertEqual(self.rows(), before)

    def test_build_refuses_to_skip_compressed_records(self):
        (self.inputs / "one.shard").write_bytes(self.records[0])
        (self.inputs / "two.pblock").touch()
        with self.assertRaisesRegex(ValueError, "catalog"):
            self.load()
        self.assertFalse(self.db.exists())

    def test_cli_reports_no_op_and_rejects_malformed_input(self):
        record = self.inputs / "one.shard"
        record.write_bytes(self.records[0])
        args = ["build", str(self.inputs), str(self.db)]
        for expected in (1, 0):
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                self.assertEqual(kb.main(args), 0)
            self.assertIn(f"indexed {expected} shards", out.getvalue())
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            self.assertEqual(kb.main([*args, "--json"]), 0)
        self.assertEqual(json.loads(out.getvalue()), {"indexed": 0, "db": str(self.db)})
        record.write_bytes(b"not a shard")
        with contextlib.redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as error:
            kb.main(args)
        self.assertEqual(error.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
