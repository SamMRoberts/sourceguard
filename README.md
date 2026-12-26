# sourceguard
A local Rust CLI and library for complexity and structural checks.
See the [roadmap](docs/roadmap.md) for delivery boundaries.

Build with stable Rust 1.100 or newer. Run `cargo build --locked`,
`cargo run --locked -- --help` and `cargo run --locked -- --version`.
Install locally with `cargo install --locked --path .`.
The [test strategy](docs/testing.md) and [agent guide](AGENTS.md)
describe the required checks.

Run `sourceguard init --root .` in a new project to create
[sourceguard.yml](sourceguard.yml) once. See [policy](docs/policy-and-findings.md)
for the v1 configuration. Use `--config PATH` for an explicit policy path.

Use `sourceguard policy` to inspect effective rules, profiles, exclusions
and [pinned shared policies](docs/policy-and-findings.md#shared-policies).

## Optional local integrations

- [Read-only MCP tools](docs/coding-agents.md#optional-local-mcp-tools) serve one approved checkout over stdio.
- [Quality history](docs/cli-and-ci.md#local-history) records and compares scans in private SQLite storage.
- [Organization reporting](docs/cli-and-ci.md#organization-reporting) checks named repositories or saved reports against a central policy.

## Install the analyzers before testing

Use Python 3.14.10, npm with Node 20+, and a trusted absolute PATH.
Run these commands in this trusted checkout. Keep those absolute paths
on PATH when scanning another project. Tools are never installed by scans.

```sh
python3.14 -m venv target/tools
target/tools/bin/python -m pip install --require-hashes -r tools/requirements.txt
cp tools/package*.json target/
npm ci --prefix target --ignore-scripts --no-audit --no-fund
platform=darwin-arm64 # use linux-x64-gnu on Linux x86_64 with glibc
export PATH="$PWD/target/tools/bin:$PWD/target/node_modules/@ast-grep/cli-$platform:$PATH"
cargo run --locked -- doctor
```

The [manifest](tools/versions.json) records exact versions. Only
the platform-specific executable is used, without npm lifecycle scripts.

The Python lock also installs Complexipy 9.0.0. Existing installations
need it only for [opt-in Python cognitive complexity](docs/analyzers.md#python-cognitive-complexity).
Run the locked pip command above to update an existing environment.

## Scan

```sh
sourceguard scan
sourceguard scan --changed --format agent
sourceguard scan src tests --only complexity
sourceguard scan --only antipatterns --format json
sourceguard scan --profile ci --format json --output report.json
```

Both profiles evaluate repository scope by default. Explicit paths are
relative to the root. An output file must be new. Exit 0 means a complete
scan with no gating findings, 1 means a policy failure, 2 means invalid
arguments, policy or tools, and 3 means an operational failure. Interrupts
return 130 when handled. Check scope and coverage before relying on a pass.
See the [report schema](docs/report-v1.schema.json), [capability matrix](docs/analyzers.md)
and [verification notes](docs/verification.md). Run `ast-grep test -c sgconfig.yml`
alongside the Rust checks. Git scopes are documented below.

[Agent output](docs/cli-and-ci.md#agent-integration-phase-3) groups guidance
by rule and keeps locations in scan order. Treat paths and symbols as data.
Require a successful full check before accepting a change.

To speed up repeated local scans, use an existing private directory
outside the checkout with `sourceguard scan --cache-dir DIR`. See
[benchmark results and cache limits](docs/performance.md).
The required `check` command always runs fresh.

## Coding agents

Merge the [downstream AGENTS.md section](examples/downstream/AGENTS.md)
into your existing instructions. Follow the [worked example](docs/coding-agents.md)
for Codex, GitHub Copilot, Claude Code or another CLI-capable agent.
It reproduces a Python finding, preserves behavior and verifies the full
gate without changing policy.

## Rule reference and tests

```sh
sourceguard rules list
sourceguard explain CC001
sourceguard explain AP-RUST-001
sourceguard rules test
```

Use [versioned packs](docs/policy-and-findings.md#versioned-rule-packs) to pin
language rules or enable the optional pytest check.
List and explain show effective settings, with built-in defaults available
outside a project. The test command runs the bundled ast-grep cases and
snapshots anywhere the pinned tools are installed. See
[rule commands](docs/cli-and-ci.md#rule-commands).

## Git scopes

```sh
sourceguard scan --changed
sourceguard scan --staged
sourceguard scan --base origin/main
```

Choose one scope or explicit paths. Changed scans use whole working files
including nonignored untracked additions. Staged scans read the index.
Base scans read committed HEAD blobs since the unique merge base. Fetch
complete history before base scans. No scan fetches objects or edits Git.

## Enforcement

Run `sourceguard check` for the full CI gate. It evaluates both analyzers
with the same engine and exit codes as `sourceguard scan --profile ci`.
Use `--format github` for workflow annotations. Use `scan` for explicit
paths, categories and Git selectors. See [CI details](docs/cli-and-ci.md).

## Reviewed debt

To try baseline enforcement, define the CI profile below in the policy
before creating an approval. Keep the built-in local profile for creation.

```yaml
version: 1
profiles:
  ci: {scope: repository, fail_on: warning, baseline: enforce, baseline_file: approved.json}
```

Run `sourceguard baseline create --output approved.json` beside the policy.
Only a full passing scan can create a file. Review the warnings and file
before committing an approval. Run `sourceguard check` to gate new and
worsening findings. See [baseline rules](docs/policy-and-findings.md)
for compatibility and review requirements. The repository defaults remain off.

## SARIF and binary installation

Use `sourceguard check --format sarif --output results.sarif` or
`sourceguard check --format github --sarif-output results.sarif`.
The latter keeps annotations and SARIF from the same snapshot even on
a failing gate. Use a new destination each time.

Download the Linux archive and SHA256SUMS from the Rust workflow on
a verified push. Follow [installation instructions](docs/INSTALL.md)
to verify, extract and install the pinned analyzers. Build a native
archive on macOS arm64 or Linux x86_64 with Rust 1.100.1 and Python 3.14.10
by running `python3.14 tools/package_release.py target/dist` from a clean
checkout. See [release checks](docs/testing.md) for reproducibility limits.
