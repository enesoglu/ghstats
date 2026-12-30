#!/usr/bin/env python3
"""Create a ghstats preview database populated with fictional traffic and releases."""

import argparse
from contextlib import closing
from datetime import datetime, timedelta, timezone
import json
from pathlib import Path
import random
import re
import sqlite3


REPOS = (
    ("alpha", "A terminal dashboard for build logs", "Rust", 280),
    ("beta", "A Markdown checklist toolkit", "TypeScript", 175),
    ("gamma", "A parser for compact log files", "Go", 92),
    ("delta", "A local job queue for Python scripts", "Python", 133),
    ("epsilon", "A library of keyboard navigation examples", "JavaScript", 50),
    ("zeta", "A set of templates for command-line tools", "Rust", 72),
    ("eta", "A validator for project configuration files", "Go", 32),
    ("theta", "A small toolkit for formatting tabular data", "Python", 45),
)

# Day offsets within the preview window, tag names, and pre-release flags.
RELEASES = {
    "alpha": (
        (3, "v1.0.0", False),
        (43, "v1.1.0", False),
        (70, "v1.2.0-beta.1", True),
        (83, "v1.2.0-rc.1", True),
    ),
    "beta": ((20, "v0.4.0", False), (64, "v0.5.0", False)),
    "delta": ((36, "v0.1.0", False),),
}


def migrate(db):
    source = (Path(__file__).resolve().parents[1] / "src/db_client.rs").read_text(encoding="utf-8")
    registry = re.search(r"const MIGRATIONS: [^=]+=\s*&\[([^\]]+)\];", source)
    if registry is None:
        raise ValueError("could not find the migration registry in src/db_client.rs")
    names = registry[1].strip().rstrip(",").split(",")
    for name in map(str.strip, names):
        function = re.search(rf"(?ms)^fn {re.escape(name)}\([^\n]*\{{\n(.*?)^\}}", source)
        if function is None:
            raise ValueError(f"could not find the {name} migration")
        # The Rust migrations contain SQL literals and line comments.
        literals = re.findall(r'//[^\n]*|"([^"\\]*(?:\\.[^"\\]*)*)"', function[1])
        statements = [sql for sql in literals if sql]
        if not statements or any("\\" in sql or not sql.strip().endswith(";") for sql in statements):
            raise ValueError(f"unsupported SQL in the {name} migration")
        for sql in statements:
            db.execute(sql)
    db.execute(f"PRAGMA user_version = {len(names)}")


def timestamp(day):
    return f"{day}T00:00:00Z"


def popular_snapshots(shares, totals, views, visitors):
    for item, share in shares.items():
        count_delta = views * share // 100
        uniques_delta = visitors * share // 100
        count, uniques = totals.get(item, (0, 0))
        totals[item] = (count + count_delta, uniques + uniques_delta)
        yield item, *totals[item], count_delta, uniques_delta


def seed_traffic(db, repo_id, name, audience, days, launch_days, rng):
    stars, forks = audience * 2, audience // 5
    referrers = {
        "search.example": 31,
        "packages.example": 18,
        "dev-forum.example": 12,
        "weekly-digest.example": 7,
    }
    paths = {
        (f"/{name}", "Overview"): 46,
        (f"/{name}/releases", "Releases"): 22,
        (f"/{name}/tree/main/docs", "Documentation"): 15,
        (f"/{name}/issues", "Issues"): 8,
    }
    referrer_totals, path_totals = {}, {}
    for offset, day in enumerate(days):
        launch = offset in launch_days
        stars += rng.randrange(2 + audience // 35) + int(launch) * (audience // 10)
        forks += int(rng.randrange(20) < 2 + audience // 50)
        weekday = day.weekday() < 5
        views = int(audience * rng.uniform(0.7, 1.3) * (1 if weekday else 0.55))
        if launch:
            views *= 3
        visitors = views * rng.randint(56, 78) // 100
        clones = max(2, views * rng.randint(8, 21) // 100)
        clone_uniques = max(1, clones * rng.randint(57, 91) // 100)
        snap = timestamp(day)
        db.execute(
            """INSERT INTO repo_stats
               (repo_id, date, stars, forks, watchers, issues, prs, clones_count, clones_uniques,
                views_count, views_uniques)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (repo_id, snap, stars, forks, stars // 30, rng.randint(2, 6) + audience // 16,
             rng.randint(0, 4), clones, clone_uniques, views, visitors),
        )
        db.executemany(
            """INSERT INTO repo_referrers (repo_id, date, referrer, count, uniques,
                                          count_delta, uniques_delta) VALUES (?, ?, ?, ?, ?, ?, ?)""",
            ((repo_id, snap, *row)
             for row in popular_snapshots(referrers, referrer_totals, views, visitors)),
        )
        db.executemany(
            """INSERT INTO repo_popular_paths (repo_id, date, path, title, count, uniques,
                                              count_delta, uniques_delta) VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
            ((repo_id, snap, *path, *counts)
             for path, *counts in popular_snapshots(paths, path_totals, views, visitors)),
        )


def seed_releases(db, repo_id, slug, audience, days, releases, rng):
    for number, (offset, tag, prerelease) in enumerate(releases, 1):
        release_id = repo_id * 100 + number
        published_at = timestamp(days[offset])
        for asset, platform in enumerate(("linux-x64.tar.gz", "windows-x64.zip"), 1):
            asset_id = release_id * 10 + asset
            downloads = 0
            for age, day in enumerate(days[offset:]):
                demand = audience // (asset * (20 if prerelease else 10))
                downloads += rng.randint(0, demand) + demand // (age + 1)
                db.execute(
                    """INSERT INTO repo_release_assets
                       (repo_id, asset_id, date, release_id, tag, asset_name, published_at, created_at,
                        download_count, prerelease) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                    (repo_id, asset_id, timestamp(day), release_id, tag, f"{slug}-{platform}",
                     published_at, published_at, downloads, prerelease),
                )


def seed(db):
    today = datetime.now(timezone.utc).date()
    days = [today - timedelta(days=offset) for offset in range(89, -1, -1)]
    rng = random.Random(42)
    for repo_id, (slug, description, language, audience) in enumerate(REPOS, 1):
        name = f"demo/{slug}"
        releases = RELEASES.get(slug, ())
        db.execute(
            """INSERT INTO repos
               (id, name, description, stars_synced, language, license, topics, created_at,
                pushed_at, releases_synced_at) VALUES (?, ?, ?, TRUE, ?, ?, ?, ?, ?, ?)""",
            (repo_id, name, description, language, "MIT", json.dumps(["sample", language.lower()]),
             timestamp(days[0] - timedelta(days=audience)), timestamp(today - timedelta(days=repo_id)),
             timestamp(today) if releases else None),
        )
        seed_traffic(db, repo_id, name, audience, days, {release[0] for release in releases}, rng)
        seed_releases(db, repo_id, slug, audience, days, releases, rng)


def create_database(path):
    # Reserve the path so a preview run cannot modify an existing database.
    with path.open("xb"):
        pass
    try:
        with closing(sqlite3.connect(path)) as db, db:
            db.execute("BEGIN")
            migrate(db)
            seed(db)
    except Exception:
        path.unlink()
        raise


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("path", type=Path, help="path to a new SQLite database")
    args = parser.parse_args()
    try:
        create_database(args.path)
    except (OSError, ValueError, sqlite3.Error) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")
