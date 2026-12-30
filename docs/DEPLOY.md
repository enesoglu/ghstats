# Automatic deploy to stats.enesoglu.com

Every push to `main` of this fork that passes the repo's checks goes live on the VPS, the same way
[latex-cv-editor](https://github.com/enesoglu/latex-cv-editor) deploys. Upstream's release pipeline
in `main.yml` (the `docker` and `publish` jobs) runs only in `vladkens/ghstats`, so it never
publishes or releases from this fork.

## What `deploy.yml` does

1. `check` runs the repo's own checks: `make check` (nightly `fmt --check`, `clippy`,
   `cargo check`) and `make test`.
2. `build` builds the Docker image and pushes `ghcr.io/enesoglu/ghstats:<full commit sha>` and
   `ghcr.io/enesoglu/ghstats:latest` to the GitHub Container Registry.
3. `deploy` (GitHub environment `production`) opens one SSH connection and passes only the image
   reference `ghcr.io/enesoglu/ghstats:<sha>` to the server's forced command `ghstats-deploy`
   (installed on the VPS; see the ops repository). The key can run nothing else. The script pulls
   that exact image, recreates the container, waits for the local `http://127.0.0.1:8095/health`
   and rolls back to the previous image if that fails.
4. The workflow then probes `https://stats.enesoglu.com`. The whole public site sits behind the
   sign-in gate, so a signed-out probe only checks that the edge answers (2xx/3xx/401/403); the
   health of the deployed commit itself is enforced by `ghstats-deploy` before SSH returns.

Runs on `main` go one at a time (the `deploy-production` concurrency group), so an older commit can
never be deployed after a newer one. Third-party actions are pinned to full commit SHAs. The
pipeline is also guarded with `github.repository == 'enesoglu/ghstats'`, so other forks of this
fork never publish or deploy anything.

## Secrets

Enable Actions for this fork once (the repository's Actions tab; GitHub keeps them off in new
forks). Then create a GitHub environment named `production` (allow only the `main` branch) with
these secrets, matching the names latex-cv-editor uses:

| Secret | Value |
| --- | --- |
| `DEPLOY_HOST` | the VPS host |
| `DEPLOY_USER` | the restricted deploy user |
| `DEPLOY_SSH_KEY` | the private key whose only allowed command is `ghstats-deploy` |
| `DEPLOY_KNOWN_HOSTS` | the host's public key line(s), as `ssh-keyscan` prints them |

Until these exist, the deploy job shows a warning and skips; `check` and `build` still run. Nothing
is ever printed from the secrets: the key and known_hosts go to a private temp file that is deleted
on exit, and SSH uses `StrictHostKeyChecking=yes` with that file only.

After the first successful build, make the `ghstats` package on
[ghcr.io](https://github.com/enesoglu?tab=packages) public once (as with the latex-cv-editor
images), so the VPS can pull it without credentials.

## Rollback

`ghstats-deploy` keeps the previous image and restores it when the health check fails. To pin an
older commit by hand, run `ghstats-deploy ghcr.io/enesoglu/ghstats:<sha>` on the VPS. The next push
to `main` deploys again; for a lasting rollback, revert the commit on `main`.
