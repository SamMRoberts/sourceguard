# Architecture and system boundaries

Status: Core scanning, CI enforcement, agent reporting and rule commands implemented for v0.1. See [roadmap](roadmap.md) for delivery order and
[decisions](decisions.md) for rationale. The initial deliverable is a CLI, not a
service or a GUI.

## Goals and non-goals

SourceGuard detects unacceptable complexity and structural coding anti-patterns
in local worktrees and CI. It runs the same versioned policy and analyzers in both
contexts, produces actionable findings, distinguishes policy failures from
incomplete scans and prevents regressions against approved baselines.

It does not prove safety, detect all design smells, resolve types/data flow,
replace language linters or run code fixes. Lizard estimates source complexity;
ast-grep matches syntax. Both remain required in the default full scan.

## Technology stack

| Component | Choice |
|---|---|
| Build/runtime | Stable Rust, Cargo, committed Cargo.lock; declare and test MSRV |
| CLI | Clap derive |
| Configuration | Serde and serde-saphyr with duplicate and unknown key rejection |
| Output | serde_json; dedicated CSV parser for analyzer exchange, SARIF 2.1.0 and GitHub annotations |
| Processes | std::process with bounded worker pool; capture streams concurrently, enforce timeout |
| Parallelism | Bounded subprocess workers initially; Rayon only if profiling justifies CPU-parallel work |
| Git | Git CLI with argument arrays and NUL-delimited path output |
| Analyzers | Pinned Lizard (Python runtime) and ast-grep (Rust binary), run as subprocesses |
| Error handling | Typed domain errors (e.g. thiserror); application context at CLI boundary |
| Tests | Cargo unit/integration tests, fixture repositories, real pinned analyzer tests |
| Packaging | Cargo and native tar archives with SHA-256 manifests and analyzer locks |
| Optional local cache | SQLite via rusqlite, bounded to four complete snapshots |
| License | MIT for SourceGuard; preserve dependency notices |

Initial supported platforms: macOS (Apple Silicon) and Linux x86_64; Windows is
not advertised until tested. Rust, Python and TypeScript are the initial rule-pack
languages, gated on fixture coverage for both analyzers. Expand to others only
after adapter capability checks. Support may differ by metric and rule.

## Data flow

```mermaid
flowchart TD
  CLI[Local CLI or CI] --> A[Application orchestration]
  A --> C[Resolve config and analyzer versions]
  A --> G[Resolve Git scope and immutable input snapshot]
  C --> P[Policy engine]
  G --> D[Bounded analyzer dispatcher]
  C --> D
  D --> L[Lizard adapter]
  D --> S[ast-grep adapter]
  D --> X[Optional Complexipy subprocess]
  X --> N
  L --> N[Normalized metrics and findings]
  S --> N
  N --> P
  P --> B[Optional approved baseline comparison]
  B --> R[Canonical result]
  R --> F[Terminal / JSON / Agent / GitHub / SARIF]
  R --> E[Exit status]
```

## Package layout

```text
Cargo.toml
Cargo.lock
AGENTS.md
docs/
src/
  main.rs
  lib.rs
  cli.rs
  cli/rules.rs         # Discovery and bundled test commands
  application.rs
  application/cache.rs # Opt-in SQLite observation reuse
  domain.rs            # Metric, Finding, RuleId, Severity, ScanResult
  catalog.rs           # Shared intent, remediation and explanation text
  packs.rs             # Embedded releases, dependencies and ID ownership
  config/inheritance.rs # Bounded local parent resolution and protected overrides
  config.rs
  default.yml
  scope/               # Filesystem/Git scope and snapshot mapping
  analyzers/
    mod.rs
    complexipy.rs      # Optional Python scores via embedded complexipy.py
    lizard.rs
    ast_grep.rs
    process.rs
  policy.rs
  report.rs
  report/              # Agent and SARIF projections, rule reference
examples/downstream/   # Reusable AGENTS.md for CLI clients
rules/
  rust/
  python/
  typescript/
rule-tests/
tools/                 # Tool versions and installer locks
tests/
  fixtures/
  golden/
.github/workflows/
sourceguard.yml        # Versioned repository policy
sgconfig.yml           # ast-grep configuration when bundled rule tests need it
```

Use a single Cargo package with a reusable library and thin binary until a real
packaging or independent ownership boundary justifies a workspace. All product and
binary naming is lowercase `sourceguard`.

## Responsibilities and dependency direction

- **domain:** Plain domain types, stable identifiers and invariants. No process,
  Git, filesystem, network or presentation dependencies.
- **config:** Load/version/validate policy and resolve effective rule catalog.
- **scope:** Enumerate eligible files, classify language, resolve Git refs and
  stage immutable bytes. Return paths relative to the scan root.
- **analyzers:** Execute and decode tool-specific output; return typed observations
  and coverage. Do not decide final severities or baselines.
- **policy:** Pure conversion of observations into findings, threshold evaluation,
  severity overrides and gating. Baseline comparison is a separate pure operation.
- **baseline:** Hash normalized identities, validate reviewed provenance and compare occurrences independently of reporting.
- **application:** Coordinate services using explicit interfaces, validate coverage,
  assemble final result and propagate failure information.
- **report:** Serialize canonical results; no independent policy evaluation.
- **cli:** Parse arguments and invoke application. Map outcomes to exit codes only once.

Conceptual interfaces (not a frozen API):
```rust
trait Analyzer {
    fn capabilities(&self) -> AnalyzerCapabilities;
    fn analyze(&self, input: &ScanInput) -> Result<AnalyzerResult, AnalyzerError>;
}
trait ScopeResolver {
    fn resolve(&self, request: &ScopeRequest) -> Result<ScanInput, ScopeError>;
}
```

Phase 1 uses functions over a shared snapshot and typed observations.
The process runner is separately injectable for timeout, version, malformed output
and error tests. Avoid interfaces for trivial pure functions. Observations live only for the current scan by default. With the
[local cache](performance.md), a verified hit replaces analyzer dispatch
after snapshot capture. Coverage, policy evaluation, baseline comparison
and rendering still run. Errors and final gate decisions are never cached.

## Coding agents

Agents are CLI clients. The [integration guide](coding-agents.md) uses
changed and staged feedback, behavior tests and a full check. The client
owns code edits and must verify exit status, report completeness and
coverage. The trusted CI check remains independent of the client.

## Execution invariants

1. Resolve policy, validate rule catalog and verify analyzer versions before scan.
2. Select and snapshot files once; both engines consume the same bytes.
3. Collect metrics/matches plus coverage, with bounded time and output.
4. Evaluate effective policy; normalize and sort by path, range, rule, symbol.
5. Classify baseline status (if enabled), assemble report, determine exit status.
6. Clean up temporary data on normal completion and errors.

A complete scan with no applicable supported files is explicitly reported as
empty, not as evidence that unsupported languages passed. CI defaults to
requiring coverage of eligible source files by their applicable checks. See
[analyzer contract](analyzers.md).

## Optional MCP boundary

The mcp subcommand in src/cli/mcp accepts newline-framed JSON-RPC
on stdio. It negotiates 2025-11-25 or 2025-06-18, advertises only tools
and accepts one active call. A reader with four queued frames keeps
cancellation available during analysis. Input over 64 KiB closes the
session. Results above 2 MiB before text duplication fail closed.
The supervisor cancels at 90 seconds and joins the worker. Existing
30-second child limits, process-group cleanup and snapshot limits apply.
Cancellation is cooperative during in-process work. No new tool starts
until cleanup finishes. Start separate processes for separate roots.
The CLI, MCP tools and CI all use application, config and catalog APIs.

## Historical evidence

Only history record requests statistics and fingerprints from the same
immutable snapshot used to evaluate policy. The application projects
observations after evaluation, while source is still available for hashing.
It persists no raw files, matched snippets or signatures. The local SQLite
history.sqlite3 has its own application ID and tables, separate from the
observation cache. Normal scans and gates never open history. Storage
shares ownership, symlink, hard link, database and row size checks with
the cache. A checksummed write and retention run in one transaction.

## Organization reporting

The organization application reads explicit local inputs sequentially
and projects validated ci results into one ordered summary. It reuses
the existing scan request for directories, checks the declared coverage
against the engine plan and validates saved outcomes with the same policy
gate. Stored history also supplies pinned release and rule digests.
Terminal, Markdown and JSON share that summary. Human views escape
source-derived paths. Repository labels and report digests retain
traceability without reproducing raw source or diagnostics.
