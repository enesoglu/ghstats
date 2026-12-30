use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};

#[test]
fn preview_seed_creates_a_populated_ghstats_database() -> anyhow::Result<()> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"));
  let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
  let path =
    std::env::temp_dir().join(format!("ghstats-preview-{}-{nanos}.db", std::process::id()));
  let python = if cfg!(windows) { "python" } else { "python3" };
  let output =
    Command::new(python).arg(root.join("scripts/seed-preview.py")).arg(&path).output()?;
  assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));

  let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
  let version: i32 = db.pragma_query_value(None, "user_version", |row| row.get(0))?;
  assert_eq!(version, 6);
  let repos: i32 =
    db.query_row("SELECT COUNT(*) FROM repos WHERE name LIKE 'demo/%'", [], |r| r.get(0))?;
  assert_eq!(repos, 8);

  let repo_histories: i32 = db.query_row(
    "SELECT COUNT(*) FROM (
       SELECT repo_id FROM repo_stats WHERE traffic
       GROUP BY repo_id
       HAVING COUNT(*) = 90 AND MAX(date(date)) = date('now')
         AND julianday(MAX(date)) - julianday(MIN(date)) = 89
         AND MIN(stars) < MAX(stars) AND MIN(forks) < MAX(forks)
         AND MIN(views_uniques) > 0 AND MIN(clones_uniques) > 0
         AND MIN(views_count - views_uniques) >= 0 AND MIN(clones_count - clones_uniques) >= 0
     )",
    [],
    |row| row.get(0),
  )?;
  assert_eq!(repo_histories, repos);

  for table in ["repo_referrers", "repo_popular_paths"] {
    let days: i32 = db.query_row(
      &format!("SELECT COUNT(DISTINCT date) FROM {table} WHERE repo_id = 1 AND count_delta > 0"),
      [],
      |row| row.get(0),
    )?;
    assert_eq!(days, 90, "{table}");
  }

  let (releases, prereleases): (i32, i32) = db.query_row(
    "SELECT COUNT(DISTINCT a.release_id), COUNT(DISTINCT CASE WHEN a.prerelease THEN a.release_id END)
     FROM repo_release_assets a JOIN repos r ON a.repo_id = r.id AND a.date = r.releases_synced_at
     WHERE r.name = 'demo/alpha' AND a.current AND a.download_count > (
       SELECT MIN(h.download_count) FROM repo_release_assets h WHERE h.asset_id = a.asset_id
     )",
    [],
    |row| Ok((row.get(0)?, row.get(1)?)),
  )?;
  assert!(releases >= 4 && prereleases >= 2);

  drop(db);
  std::fs::remove_file(path)?;
  Ok(())
}
