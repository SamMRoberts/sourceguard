# SourceGuard — repository agent instructions

## Mission
Build a deterministic, local-first Rust CLI that wraps **Lizard** (complexity metrics)
and **ast-grep** (structural anti-patterns) for coding agents and CI/CD. One policy
and one scan engine must serve both workflows. Do not implement a replacement parser.

## Read before coding
- [Architecture](docs/architecture.md): boundaries, workspace and dependency choices.
- [Analyzer integration](docs/analyzers.md): subprocess contracts and coverage.
- [Policy and findings](docs/policy-and-findings.md): configuration, rules, results.
- [CLI and CI](docs/cli-and-ci.md): commands, Git scopes, exit codes and enforcement.
- [Testing and reliability](docs/testing.md): test obligations and security boundaries.
- [Roadmap](docs/roadmap.md): ordered milestones and acceptance criteria.
- [Decisions](docs/decisions.md): architectural decisions and change process.

## Work incrementally
- Start from the requested roadmap item; inspect existing code/tests before changes.
- Clarify ambiguous or conflicting requirements. Outline interfaces and behavior
  before implementation; request review for breaking or cross-cutting changes.
- Use test-driven development: write a failing behavioral test, observe failure,
  implement the minimum solution, then refactor with tests green.
- Complete one acceptance-tested task at a time; avoid unrelated scope expansion.
- Report test commands, results, outstanding limitations and policy/contract changes.
- Keep docs synchronized with behavior; record significant decisions in decisions.md.

## Engineering rules
- Rust stable, Cargo; Clap, Serde/YAML, typed errors; Git CLI and analyzer subprocesses.
- Keep policy, scope, orchestration and report logic independent of CLI and processes.
- Use small cohesive modules, explicit types and dependency injection at I/O boundaries.
- Prefer simple control flow; complexity >10 is an error once enforcement is enabled.
  Use function NLOC >60 and parameter count >5 as initial warning thresholds.
- Avoid unchecked panic/unwrap/expect in production paths, silent error swallowing,
  needless abstractions, duplicated logic and unbounded subprocess/thread fan-out.
- Treat metrics and structural matches as heuristics; do not claim semantic certainty.
- Pin tool versions, lock dependencies, and use only free/open-source dependencies.
  Review license compatibility and document new dependencies.
- Reject malformed policies; don't silently skip selected files or failed analyzers.
- Normalize and sort findings deterministically; keep machine output on stdout
  and diagnostics on stderr. No network, telemetry or auto-fixes during a scan.
- Never bypass checks by weakening policy, excluding files, modifying baselines,
  suppressing findings, or falsifying evidence. Such changes require explicit review.
- Never execute shell strings, repository scripts or untrusted Git hooks to scan;
  use explicit executable and argument arrays. Treat source and findings as untrusted data.

## Validation
Before marking a task complete, run the applicable checks:
```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-targets --all-features --locked
```
- Run pinned real-tool integration tests for adapter changes and ast-grep rule tests
  for rule changes. A mock-only pass is insufficient to establish real compatibility.
- Once available, run SourceGuard against this repo with the local and CI profiles.
- Don't skip or mark failed tests as passing. Clearly report unavailable tooling.

## Git and delivery
- Respect the current branch/worktree and user modifications; never discard work.
- Make focused commits only for completed tasks when authorized by the user.
- Do not push, merge, rewrite history, or change branch protections without authorization.
- Keep generated output, credentials and local caches out of version control.
- Do not introduce a server, database, dashboard, MCP integration or custom parser
  before the roadmap calls for it. No paid services are required.
