import contextlib
import io
import sqlite3
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import opening_catalog as catalog


def fixture():
    header = [catalog.SCHEMA, "gen9ou", "pikapro-teams:sets", "heuristic-v2",
              "a"*40, "b"*40, "c"*64, "3", "2"]
    games = [
        ("3", "3", "1"*64, "p1", "4", "13", "a,b,c,d,e,f", "x,y,z,j,k,l", "switch:b", "move:toxic"),
        ("4", "4", "2"*64, "draw", "7", "22", "a,b,c,d,e,f", "x,y,z,j,k,l", "move:a", "tera:b"),
    ]
    return "".join("\t".join(row)+"\n" for row in (header, *games, ("end", "2", "d"*64)))


class CatalogTests(unittest.TestCase):
    def test_leads_seats_draws_and_cluster_errors(self):
        with contextlib.closing(sqlite3.connect(":memory:")) as db:
            catalog.ingest(db, io.StringIO(fixture()), 3, 2)
            self.assertEqual(list(catalog.decisions(db, "x", "a"))[1:], [
                ("move:toxic", 1, 0.5, 0, 1, None), ("tera:b", 1, 0.5, 0.5, 1, None),
            ])
            self.assertIn(("lead", "a", 2, 3, 2, 0.25), catalog.population(db))
            self.assertIn(("member", "y", 2, 1, 2, 0.25), catalog.population(db))
            with self.assertRaises(ValueError):
                list(catalog.decisions(db, "a", "b"))
            for update in ("UPDATE seats SET choice='switch:a' WHERE lead='a'",
                           "UPDATE games SET outcome='incomplete'", "UPDATE games SET pair=2",
                           "DELETE FROM games", "UPDATE source SET schema='other'",
                           "UPDATE seats SET sixth=lead"):
                with self.subTest(update=update), self.assertRaises(sqlite3.IntegrityError):
                    db.execute(update)

    def test_reversed_teams_count_as_one_group(self):
        with contextlib.closing(sqlite3.connect(":memory:")) as db:
            catalog.ingest(db, io.StringIO(fixture()), 3, 2)
            reverse = 3 ^ catalog.MASK
            db.execute("INSERT INTO games VALUES (?,3,?,'p1',6,20)", (reverse, bytes(32)))
            db.execute("""INSERT INTO seats SELECT ?,3-seat,lead,second,third,fourth,fifth,sixth,choice
                          FROM seats WHERE seed=3""", (reverse,))
            self.assertIn(("member", "b", 3, 3, 2, 0), catalog.population(db))
            self.assertEqual(list(catalog.decisions(db, "a"))[-1], ("switch:b", 2, 2/3, 0.5, 1, None))

    def test_compare_only_matches_shown_actions_on_their_own_games(self):
        with contextlib.closing(sqlite3.connect(":memory:")) as db, patch.object(catalog.subprocess, "Popen") as run:
            catalog.ingest(db, io.StringIO(fixture()), 3, 2)
            args = SimpleNamespace(cmd="compare", lead="a", rival="x", exporter="native")
            child = run.return_value.__enter__.return_value
            rows = ("3\t1\tswitch:b\t3\tswitch:b/switch:b/2,move:a/move:a/0,tera:a/tera:a/2\n"
                    "4\t1\tmove:a\t2\tswitch:b/move:a/1,move:a/move:a/1\n")
            receipt = f"end\t2\t5\t{'e'*64}\n"
            child.stdout = io.StringIO(rows + receipt)
            child.wait.return_value = 0
            report = list(catalog.report(db, args))
            self.assertEqual(report[3], ("a", "x", 2, 2, 5, "e"*64))
            self.assertEqual(report[5:], [
                ("move:a", 1, 0.5, 0.5, None, 2, 0, 0.25, 0.75, -0.5, 2, 0.5),
                ("switch:b", 1, 0.5, 1, None, 2, 1, 0.75, 0.75, 0, 2, 0),
                ("tera:a", 0, 0, None, None, 1, 0, 1, 1, 0, 1, None),
            ])
            for text, status in [(rows, 0), (rows + receipt.replace("\t5\t", "\t6\t"), 0),
                                 (rows + receipt, 1), (rows + receipt + "\n", 0)]:
                child.stdout = io.StringIO(text)
                child.wait.return_value = status
                with self.assertRaises(ValueError):
                    list(catalog.report(db, args))
            self.assertEqual(list(catalog.query_rows(db, "x", "wrong")), [])
            self.assertEqual([r[0] for r in catalog.query_rows(db, "x", None)], [2, 2])

    def test_compare_rejects_missing_duplicate_or_inconsistent_alternatives(self):
        line = "3\t1\tswitch:b\t2\tswitch:b/switch:b/2,move:a/move:a/0\n"
        for invalid in [line.replace("3\t1", "4\t1"), line.replace("3\t1", "3\t2"),
                        line.replace("move:a", "switch:b"), line.replace("move:a/0", "move:b/0"),
                        line.replace("/2,", "/1,"), line.replace("/0", "/3"), line.replace("\t2\t", "\t1\t")]:
            with self.assertRaises(ValueError):
                catalog.outcomes(io.StringIO(invalid), 3, 1, "switch:b", 2)

    def test_bad_source_gaps_and_incomplete_streams(self):
        text = fixture()
        for invalid in (text.replace(catalog.SCHEMA, "other"), text.replace("\n4\t4", "\n6\t6"),
                        text.replace("switch:b", "switch:x"), text.replace("2"*64, "1"*64),
                        text.split("end\t")[0], text + "extra\n"):
            with self.subTest(text=invalid), contextlib.closing(sqlite3.connect(":memory:")) as db:
                with self.assertRaises((ValueError, sqlite3.IntegrityError)):
                    catalog.ingest(db, io.StringIO(invalid), 3, 2)

    def test_incomplete_jobs_leave_no_catalog_and_cannot_overwrite(self):
        with tempfile.TemporaryDirectory() as work, patch.object(catalog.subprocess, "Popen") as process:
            dest = Path(work) / "data.db"
            args = SimpleNamespace(db=dest, archive="archive", exporter="native", first=3, count=2)
            export = process.return_value.__enter__.return_value
            for text, status in ((fixture()[:-5], 0), (fixture(), 1)):
                export.stdout = io.StringIO(text)
                export.wait.return_value = status
                with self.assertRaises(ValueError):
                    catalog.catalog(args)
                self.assertFalse(dest.exists())
            export.stdout = io.StringIO(fixture())
            export.wait.return_value = 0
            with contextlib.redirect_stdout(io.StringIO()):
                catalog.catalog(args)
            good = dest.read_bytes()
            with self.assertRaises(ValueError):
                catalog.catalog(args)
            self.assertEqual(dest.read_bytes(), good)
            with contextlib.closing(sqlite3.connect(dest)) as db:
                self.assertEqual(db.execute("PRAGMA integrity_check").fetchone(), ("ok",))
                self.assertEqual(db.execute("SELECT count(*) FROM seats").fetchone(), (4,))
                self.assertEqual(db.execute("SELECT count(*) FROM species").fetchone(), (14,))
