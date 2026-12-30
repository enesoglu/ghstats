# Preview ghstats with sample data
From the repository root, run `python3 scripts/seed-preview.py preview.db` (`python` on Windows). Use a fresh database path.
In Bash, run `DB_PATH=preview.db GITHUB_TOKEN=preview-placeholder GITHUB_TOKEN_FILE='' GHS_DISABLE_VERSION_CHECK=true cargo run --locked`.
In PowerShell, run `$env:DB_PATH='preview.db'; $env:GITHUB_TOKEN='preview-placeholder'; $env:GITHUB_TOKEN_FILE=''; $env:GHS_DISABLE_VERSION_CHECK='true'; cargo run --locked`.
Open <http://127.0.0.1:8080/> or <http://127.0.0.1:8080/demo/alpha>. The dummy token causes a background sync error while the pages continue to read the sample data.
