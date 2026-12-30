//! The deploy pipeline is policy, not just configuration: a push to main of this fork builds the
//! image, pushes it to ghcr.io and hands the image reference to the server's forced command, while
//! upstream's release jobs must never run here. These tests lock that in: weakening
//! .github/workflows/deploy.yml or re-enabling upstream's release pipeline in the fork fails
//! `cargo test`.

use std::fs;
use std::path::Path;

const DEPLOY: &str = ".github/workflows/deploy.yml";
const MAIN: &str = ".github/workflows/main.yml";
const DOCS: &str = "docs/DEPLOY.md";
const FORK_GUARD: &str =
  "if: github.repository == 'enesoglu/ghstats' && github.ref == 'refs/heads/main'";

fn read(relative: &str) -> String {
  let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
  fs::read_to_string(&path)
    .unwrap_or_else(|e| panic!("cannot read {relative}: {e}"))
    .replace("\r\n", "\n")
}

/// The block of `name` under `jobs:`, from its two-space-indented key to the next one.
fn job(yaml: &str, name: &str) -> String {
  let key = format!("  {name}:");
  let lines: Vec<&str> = yaml.lines().collect();
  let start = lines
    .iter()
    .position(|l| l.starts_with(&key))
    .unwrap_or_else(|| panic!("job {name} not found"));
  let end = lines
    .iter()
    .skip(start + 1)
    .position(|l| l.starts_with("  ") && !l.starts_with("    ") && l.ends_with(':'))
    .map(|offset| start + 1 + offset)
    .unwrap_or(lines.len());
  lines[start..end].join("\n")
}

#[test]
fn deploy_triggers_only_on_push_to_main_of_this_fork() {
  let yaml = read(DEPLOY);
  assert!(
    yaml.contains("on:\n  push:\n    branches: [main]\n"),
    "the only trigger is a push to main"
  );
  assert!(!yaml.contains("pull_request"), "outside code must never run in this workflow");
  assert!(!yaml.contains("workflow_dispatch"), "no manual trigger");
  for name in ["check", "build", "deploy"] {
    assert!(job(&yaml, name).contains(FORK_GUARD), "{name} runs only in this fork on main");
  }
}

#[test]
fn permissions_stay_minimal() {
  let yaml = read(DEPLOY);
  assert!(yaml.contains("permissions:\n  contents: read\n"), "workflow-wide default is read-only");
  let build = job(&yaml, "build");
  assert!(build.contains("packages: write"), "only the build job may write packages");
  assert!(!yaml.contains("contents: write"), "nothing needs write access to the repository");
  assert!(job(&yaml, "deploy").contains("permissions: {}"), "the deploy job gets no token at all");
}

#[test]
fn third_party_actions_are_pinned_to_full_commit_shas() {
  for line in read(DEPLOY).lines() {
    let trimmed = line.trim_start();
    let uses =
      trimmed.strip_prefix("- uses: ").or_else(|| trimmed.strip_prefix("uses: ")).unwrap_or("");
    if uses.is_empty() {
      continue;
    }
    let pin = uses.split_whitespace().next().unwrap_or_default();
    let sha = pin.rsplit('@').next().unwrap_or_default();
    assert!(
      sha.len() == 40 && sha.chars().all(|c| c.is_ascii_hexdigit()),
      "action {pin} must be pinned to a full commit SHA"
    );
  }
}

#[test]
fn checks_gate_the_build_and_the_image_tags() {
  let yaml = read(DEPLOY);
  let check = job(&yaml, "check");
  assert!(check.contains("make check"), "fmt --check + clippy + cargo check run first");
  assert!(check.contains("make test"), "cargo test runs first");
  let build = job(&yaml, "build");
  assert!(build.contains("needs: [check]"), "the image is built only after the checks pass");
  assert!(build.contains("push: true"));
  assert!(
    build.contains("ghcr.io/enesoglu/ghstats:${{ github.sha }}"),
    "the commit sha tags the image"
  );
  assert!(build.contains("ghcr.io/enesoglu/ghstats:latest"), "latest also points at this build");
  assert!(job(&yaml, "deploy").contains("needs: [build]"), "deploys only a published image");
}

#[test]
fn deploy_is_guarded_ssh_plus_public_probe() {
  let yaml = read(DEPLOY);
  let deploy = job(&yaml, "deploy");
  assert!(deploy.contains("name: production"), "the deploy job uses the production environment");
  assert!(deploy.contains("url: https://stats.enesoglu.com"));
  assert!(deploy.contains("Check deployment secrets"), "a guard step checks the secrets first");
  for secret in ["DEPLOY_HOST", "DEPLOY_USER", "DEPLOY_SSH_KEY", "DEPLOY_KNOWN_HOSTS"] {
    assert!(deploy.contains(secret), "{secret} must be checked and used");
  }
  assert!(
    deploy.contains("StrictHostKeyChecking=yes"),
    "the host key is verified, never accepted blindly"
  );
  assert!(deploy.contains("UserKnownHostsFile"), "host keys come from the known_hosts secret");
  assert!(deploy.contains("ConnectionAttempts=1"), "one SSH connection, never retried");
  assert!(
    deploy.contains("\"ghcr.io/enesoglu/ghstats:${GITHUB_SHA}\""),
    "the SSH command's whole input is the image reference"
  );
  assert!(deploy.contains("https://stats.enesoglu.com"), "the public site is probed afterwards");
  assert!(yaml.contains("group: deploy-production"), "runs on main go one at a time");
  assert!(yaml.contains("cancel-in-progress: false"), "a running deploy is never cancelled");
}

#[test]
fn upstream_release_jobs_stay_upstream() {
  let yaml = read(MAIN);
  for name in ["docker", "publish"] {
    assert!(
      job(&yaml, name).contains("if: github.repository == 'vladkens/ghstats'"),
      "{name} is upstream's release pipeline and must not run in this fork"
    );
  }
  assert!(yaml.contains("  test:"), "the test job keeps running for this fork's PRs");
}

#[test]
fn deploy_docs_name_the_secrets() {
  let docs = read(DOCS);
  for token in [
    "DEPLOY_HOST",
    "DEPLOY_USER",
    "DEPLOY_SSH_KEY",
    "DEPLOY_KNOWN_HOSTS",
    "production",
    "ghcr.io/enesoglu/ghstats",
  ] {
    assert!(docs.contains(token), "docs/DEPLOY.md must document {token}");
  }
}
