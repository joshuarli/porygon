"""Replay-backed Gen 9 OU opening catalog. All observations are experimental."""

import contextlib
import itertools
import math
import os
import re
import sqlite3
import subprocess
import tempfile
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

SCHEMA = "experimental-openings-1"
SOURCE_COLUMNS = ("schema", "format", "generator", "policy", "donor", "oracle", "manifest", "first", "games", "digest")
MASK = 0x5EED
TABLES = f"""
PRAGMA foreign_keys=ON;
CREATE TABLE source (
    schema TEXT PRIMARY KEY NOT NULL CHECK(schema='{SCHEMA}'),
    format TEXT NOT NULL CHECK(format='gen9ou'),
    generator TEXT NOT NULL CHECK(generator='pikapro-teams:sets'),
    policy TEXT NOT NULL CHECK(policy='heuristic-v2'),
    donor TEXT NOT NULL CHECK(length(donor)=40), oracle TEXT NOT NULL CHECK(length(oracle)=40),
    manifest TEXT NOT NULL CHECK(length(manifest)=64),
    first INTEGER NOT NULL CHECK(first>=0), games INTEGER NOT NULL CHECK(games>0),
    digest TEXT NOT NULL CHECK(length(digest)=64)
);
CREATE TABLE games (
    seed INTEGER PRIMARY KEY CHECK(seed>=0),
    pair INTEGER NOT NULL CHECK(pair=min(seed, (seed | {MASK}) - (seed & {MASK}))),
    match_id BLOB UNIQUE NOT NULL CHECK(length(match_id)=32),
    outcome TEXT NOT NULL CHECK(outcome IN ('p1','p2','draw')),
    turns INTEGER NOT NULL CHECK(turns>0), decisions INTEGER NOT NULL CHECK(decisions>=4)
);
CREATE TABLE seats (
    seed INTEGER NOT NULL REFERENCES games(seed), seat INTEGER NOT NULL CHECK(seat IN (1,2)),
    lead TEXT NOT NULL, second TEXT NOT NULL CHECK(second!=lead),
    third TEXT NOT NULL CHECK(third NOT IN (lead,second)),
    fourth TEXT NOT NULL CHECK(fourth NOT IN (lead,second,third)),
    fifth TEXT NOT NULL CHECK(fifth NOT IN (lead,second,third,fourth)),
    sixth TEXT NOT NULL CHECK(sixth NOT IN (lead,second,third,fourth,fifth)),
    choice TEXT NOT NULL CHECK(choice GLOB 'move:?*' OR choice GLOB 'tera:?*' OR choice='recharge'
        OR (choice GLOB 'switch:?*' AND substr(choice,8) IN (second,third,fourth,fifth,sixth))),
    PRIMARY KEY (seed,seat)
) WITHOUT ROWID;
CREATE TABLE species (
    role TEXT NOT NULL CHECK(role IN ('member','lead')), species TEXT NOT NULL,
    samples INTEGER NOT NULL CHECK(samples>0),
    half_points INTEGER NOT NULL CHECK(half_points BETWEEN 0 AND 2*samples),
    groups_n INTEGER NOT NULL CHECK(groups_n BETWEEN 1 AND samples),
    se REAL CHECK((se IS NULL AND groups_n=1) OR (se IS NOT NULL AND groups_n>1 AND se>=0)),
    PRIMARY KEY (role,species)
) WITHOUT ROWID;
CREATE VIEW openings AS
    SELECT g.seed, g.pair, s.seat, s.lead, r.lead AS rival, s.choice,
           CASE WHEN g.outcome='draw' THEN 1 WHEN g.outcome='p'||s.seat THEN 2 ELSE 0 END AS points
    FROM games g JOIN seats s ON s.seed=g.seed JOIN seats r ON r.seed=s.seed AND r.seat=3-s.seat;
"""


@dataclass
class Estimate:
    samples: int = 0
    points: int = 0
    groups: int = 0
    square: int = 0
    product: int = 0
    weight: int = 0

    def add(self, count, points):
        self.samples += count
        self.points += points
        self.groups += 1
        self.square += points * points
        self.product += points * count
        self.weight += count * count

    def error(self):
        if self.groups < 2:
            return None
        mean = self.points / self.samples
        residual = self.square - 2 * mean * self.product + mean ** 2 * self.weight
        return math.sqrt(max(residual, 0) * self.groups / (self.groups - 1)) / (2 * self.samples)


def population(db):
    stats = defaultdict(Estimate)
    rows = db.execute("""
        SELECT g.pair, g.outcome, s.seat, s.lead, s.second, s.third, s.fourth, s.fifth, s.sixth
        FROM games g JOIN seats s ON g.seed=s.seed ORDER BY g.pair,g.seed,s.seat
    """)
    for _, pair in itertools.groupby(rows, key=lambda r: r[0]):
        group = defaultdict(list)
        for _, outcome, seat, *members in pair:
            value = 1 if outcome == "draw" else 2 * (outcome == f"p{seat}")
            group[("lead", members[0])].append(value)
            for member in members:
                group[("member", member)].append(value)
        for key, values in group.items():
            stats[key].add(len(values), sum(values))
    return [(role, species, x.samples, x.points, x.groups, x.error())
            for (role, species), x in sorted(stats.items())]


def fields(stream, width):
    line = stream.readline(2049)
    cells = line.removesuffix("\n").split("\t")
    if len(cells) != width or not line.endswith("\n") or len(line) > 2048:
        raise ValueError("incomplete or malformed native opening stream")
    return cells


def ingest(db, stream, start, count):
    header = fields(stream, 9)
    if (header[:4] != [SCHEMA, "gen9ou", "pikapro-teams:sets", "heuristic-v2"]
            or header[-2:] != [str(start), str(count)] or start < 0 or count < 1
            or not all(re.fullmatch("[0-9a-f]{40}", x) for x in header[4:6])
            or not re.fullmatch("[0-9a-f]{64}", header[6])):
        raise ValueError("wrong source or schedule")

    def records():
        for expected in range(start, start + count):
            seed, pair, match_id, outcome, turns, n, a, b, x, y = fields(stream, 10)
            if (int(seed) != expected or int(pair) != min(expected, expected ^ MASK)
                    or not re.fullmatch("[0-9a-f]{64}", match_id) or outcome not in ("p1", "p2", "draw")
                    or int(turns) < 1 or int(n) < 4):
                raise ValueError(f"invalid game at {expected}")
            for team, choice in ((a, x), (b, y)):
                if (not re.fullmatch("[a-z0-9]+(,[a-z0-9]+){5}", team)
                        or len(set(team.split(","))) != 6
                        or not re.fullmatch("(move|tera|switch):[a-z0-9]+|recharge", choice)
                        or choice.startswith("switch:") and choice[7:] not in team.split(",")[1:]):
                    raise ValueError(f"invalid roster or choice at {expected}")
            yield int(seed), int(pair), bytes.fromhex(match_id), outcome, int(turns), int(n), a, b, x, y

    db.executescript(TABLES)
    rows = records()
    while batch := list(itertools.islice(rows, 2048)):
        db.executemany("INSERT INTO games VALUES (?,?,?,?,?,?)", (r[:6] for r in batch))
        db.executemany("INSERT INTO seats VALUES (?,?,?,?,?,?,?,?,?)",
                       ((r[0], i + 1, *r[6+i].split(","), r[8+i]) for r in batch for i in range(2)))
    end, total, digest = fields(stream, 3)
    if (end != "end" or int(total) != count or not re.fullmatch("[0-9a-f]{64}", digest)
            or stream.read(1)):
        raise ValueError("invalid native completion record")
    db.execute("INSERT INTO source VALUES (?,?,?,?,?,?,?,?,?,?)", [*header, digest])


def catalog(args):
    path = Path(args.db)
    if path.exists():
        raise ValueError("destination must be new")
    cmd = [args.exporter, "export", args.archive, str(args.first), str(args.count)]
    with tempfile.TemporaryDirectory(dir=path.parent, prefix=".openings-") as work:
        pending = Path(work) / "catalog.db"
        with contextlib.closing(sqlite3.connect(pending)) as db:
            with subprocess.Popen(cmd, stdout=subprocess.PIPE, text=True, encoding="ascii") as child:
                ingest(db, child.stdout, args.first, args.count)
                if child.wait():
                    raise ValueError("native opening export failed")
            db.execute("CREATE INDEX by_pair ON games(pair)")
            db.execute("CREATE INDEX by_lead ON seats(lead,seed)")
            db.executemany("INSERT INTO species VALUES (?,?,?,?,?,?)", population(db))
            db.commit()
            if db.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
                raise ValueError("catalog integrity check failed")
        os.link(pending, path)
    print(f"indexed {args.count} experimental games")


def decisions(db, lead, rival=None):
    sql = "SELECT pair,choice,points FROM openings WHERE lead=?"
    params = [lead]
    if rival is not None:
        sql += " AND rival=?"
        params.append(rival)
    stats = defaultdict(Estimate)
    rows = db.execute(sql + " ORDER BY pair,choice", params)
    for (_, key), chunk in itertools.groupby(rows, key=lambda r: r[:2]):
        values = [r[2] for r in chunk]
        stats[key].add(len(values), sum(values))
    if not stats:
        raise ValueError("no observed opening for that lead or matchup")
    total = sum(x.samples for x in stats.values())
    yield "accepted", "samples", "frequency", "score", "groups", "score_se"
    for choice, x in sorted(stats.items()):
        yield choice, x.samples, x.samples / total, x.points / (2 * x.samples), x.groups, x.error()


def query_rows(db, lead, rival):
    sql = """
        SELECT s.seat,g.seed,g.pair,lower(hex(g.match_id)),g.outcome,g.turns,g.decisions,
               a.lead||','||a.second||','||a.third||','||a.fourth||','||a.fifth||','||a.sixth,
               b.lead||','||b.second||','||b.third||','||b.fourth||','||b.fifth||','||b.sixth,
               a.choice,b.choice
        FROM seats s JOIN games g ON g.seed=s.seed
        JOIN seats a ON a.seed=s.seed AND a.seat=1
        JOIN seats b ON b.seed=s.seed AND b.seat=2
        WHERE s.lead=?
    """
    params = [lead]
    if rival is not None:
        sql += " AND CASE s.seat WHEN 1 THEN b.lead ELSE a.lead END=?"
        params.append(rival)
    return db.execute(sql + " ORDER BY g.pair,g.seed,s.seat", params)


def outcomes(stream, seed, seat, accepted, points):
    recorded_seed, side, initial, count, attempts = fields(stream, 5)
    if (recorded_seed, side) != (str(seed), str(seat)):
        raise ValueError("wrong game or acting seat")
    results = {}
    for attempt in attempts.split(","):
        proposed, actual, score = attempt.split("/")
        if (proposed in results or not re.fullmatch(r"(move|tera|switch):[a-z0-9]+|recharge", proposed)
                or score not in {"0", "1", "2"}):
            raise ValueError("invalid counterfactual action")
        results[proposed] = (actual, int(score))
    if (str(len(results)) != count or any(label not in results for label, _ in results.values())
            or results.get(initial) != (accepted, points)):
        raise ValueError("missing option, invalid retry or changed incumbent")
    return results


def compare(db, args, source):
    action = defaultdict(Estimate)
    forced = defaultdict(Estimate)
    gains = defaultdict(Estimate)
    refused = defaultdict(int)
    samples = trials = groups = 0
    rows = query_rows(db, args.lead, args.rival)
    cmd = [args.exporter, "compare", source[6]]
    with subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="ascii") as child:
        for _, games in itertools.groupby(rows, key=lambda row: row[2]):
            groups += 1
            cluster = defaultdict(list)
            for row in games:
                seat, seed, _, _, outcome = row[:5]
                points = 1 if outcome == "draw" else 2 * (outcome == f"p{seat}")
                choice = row[8 + seat]
                child.stdin.write("\t".join(map(str, row)) + "\n")
                child.stdin.flush()
                result = outcomes(child.stdout, seed, seat, choice, points)
                samples += 1
                trials += len(result)
                for proposed, (actual, score) in result.items():
                    cluster[proposed].append((score, points, choice == proposed))
                    refused[proposed] += proposed != actual
            for key, values in cluster.items():
                played = [base for _, base, chosen in values if chosen]
                if played:
                    action[key].add(len(played), sum(played))
                forced[key].add(len(values), sum(score for score, _, _ in values))
                gains[key].add(len(values), sum(score - base for score, base, _ in values))
        child.stdin.close()
        if not samples:
            raise ValueError("no observed opening for that lead or matchup")
        end, n, games, digest = fields(child.stdout, 4)
        if ((end, n, games) != ("end", str(samples), str(trials))
                or not re.fullmatch("[0-9a-f]{64}", digest) or child.stdout.read(1) or child.wait()):
            raise ValueError("invalid counterfactual receipt")
    yield SOURCE_COLUMNS
    yield source
    yield "lead", "rival", "observations", "groups", "interventions", "digest"
    yield args.lead, args.rival, samples, groups, trials, digest
    yield ("action", "observed", "frequency", "observed_score", "observed_se", "shown", "refused",
           "attempt_score", "matched_base", "gain", "groups", "gain_se")
    for key in sorted(forced):
        seen, attempt, delta = action[key], forced[key], gains[key]
        scale = 2 * attempt.samples
        yield (key, seen.samples, seen.samples / samples,
               seen.points / (2 * seen.samples) if seen.samples else None, seen.error(),
               attempt.samples, refused[key], attempt.points / scale, (attempt.points - delta.points) / scale,
               delta.points / scale, delta.groups, delta.error())


def report(db, args):
    row = db.execute("SELECT * FROM source").fetchone()
    if not row or row[0] != SCHEMA:
        raise ValueError("expected an experimental opening catalog")
    if args.cmd == "compare":
        yield from compare(db, args, row)
    elif args.cmd == "evidence":
        yield SOURCE_COLUMNS
        yield row
        yield "outcome", "games", "turns", "decisions"
        yield from db.execute("SELECT outcome,count(*),sum(turns),sum(decisions) FROM games GROUP BY outcome ORDER BY outcome")
    elif args.cmd == "team":
        teams = db.execute("""
            SELECT g.seed,lower(hex(g.match_id)),s.seat,s.lead,s.second,s.third,s.fourth,s.fifth,s.sixth,
                   s.choice,g.outcome FROM games g JOIN seats s ON g.seed=s.seed WHERE g.seed=? ORDER BY s.seat
        """, (args.seed,)).fetchall()
        if len(teams) != 2:
            raise ValueError("unknown or incomplete game")
        yield "seed", "match", "seat", "lead", "second", "third", "fourth", "fifth", "sixth", "accepted", "outcome"
        yield from teams
    elif args.cmd == "weights":
        yield row
        yield "role", "species", "samples", "half_points", "groups", "se"
        yield from db.execute("SELECT * FROM species ORDER BY role, species")
    else:
        yield from decisions(db, args.lead, getattr(args, "rival", None))


def run(args):
    if args.cmd == "catalog":
        catalog(args)
        return
    uri = Path(args.db).resolve().as_uri() + "?mode=ro"
    with contextlib.closing(sqlite3.connect(uri, uri=True)) as db:
        for row in report(db, args):
            print(*("-" if x is None else x for x in row), sep="\t")


def commands(sub):
    build = sub.add_parser("catalog", help="Replay experimental Sets heuristic blocks into a new SQLite database")
    build.add_argument("archive")
    build.add_argument("first", type=int)
    build.add_argument("count", type=int)
    build.add_argument("db")
    build.add_argument("--exporter", default="target/release/examples/experience")
    build.set_defaults(handler=run)
    for cmd, help_text in (
        ("decision", "List observed opening choices for a lead"),
        ("matchup", "Condition opening choices on the rival lead"),
        ("compare", "Replay all shown choices for a lead, with the same opponent, seed and continuation"),
        ("team", "Show ordered rosters and first accepted choices by seed"),
        ("evidence", "Show the synthetic source, revisions, coverage and outcomes"),
        ("weights", "Export the member and lead estimates as TSV"),
    ):
        parser = sub.add_parser(cmd, help=help_text)
        parser.add_argument("db")
        if cmd in ("decision", "matchup", "compare"):
            parser.add_argument("lead", help="Showdown species ID")
        if cmd == "matchup":
            parser.add_argument("rival", help="rival Showdown species ID")
        if cmd == "compare":
            parser.add_argument("rival", nargs="?", help="optional rival Showdown species ID")
            parser.add_argument("--exporter", default="target/release/examples/experience")
        if cmd == "team":
            parser.add_argument("seed", type=int)
        parser.set_defaults(handler=run)
