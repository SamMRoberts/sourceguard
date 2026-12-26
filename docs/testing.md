# Test and reliability strategy

All implementation follows red/green/refactor. Tests establish behavior and
regression guarantees before rule packs or analyzer adapters are trusted.

## Test layers

| Layer | Scope | Examples |
|---|---|---|
| Unit | Pure domain, policy and report logic | Threshold equality, ordering, severity and config validation |
| Adapter contract | Injected process runner + golden real tool outputs | CSV quotes, JSON positions, expected nonzero exit, malformed/truncated streams |
| Rule regression | ast-grep valid/invalid fixtures | Positive, negative, nested, test-context and near-miss samples |
| Real integration | Pinned Lizard and ast-grep | Known CCN/NLOC/parameters; real YAML rule hits and clean code |
| Git integration | Temporary initialized repositories | Index vs worktree, renames, deletions, base and shallow refs |
| End-to-end | Compiled CLI in fixture repo | Exit codes, complete reports, profile consistency, deterministic sorting |
| CI integration | Ubuntu job (macOS disabled in the matrix) | Real-tool availability, workflow annotations, gate fails on violations |

Mock-only tests cannot substantiate actual analyzer support. Generate golden
outputs from the pinned tools and commit provenance; do not hand-invent
tool-format fixtures as evidence of compatibility. Deliberately malformed
fixtures are appropriate for negative parsing tests. No network required for
normal tests after pinned dependencies/tools are installed.

## Required scenario matrix

- Both engines execute and report a known clean fixture (0) and violating fixture (1).
- Metrics at threshold pass; one above threshold fails/warns per policy.
- Warning-only result passes default CI; warning-gate profile fails it.
- Disabled/unapplicable rules do not appear as actionable findings; coverage is clear.
- Missing tool, version mismatch, invalid config, unsupported required language,
  timeout, crash, malformed JSON/CSV, missing file, and incomplete coverage never pass.
- Known expected analyzer violation exit does not become an operational error.
- UTF-8 multibyte characters, spaces, quotes, newline in paths, and path traversal
  cannot corrupt output or escape root. Unsupported path encoding reports error.
- Staged scan reads index bytes despite a conflicting unstaged change.
- Changed scan includes nonignored untracked; deleted paths never scanned.
- Base scan uses HEAD bytes and merge-base, rejects unresolved/shallow ref.
- Both tools consume the same snapshot; worktree race cannot produce mixed reports.
- Empty repo/source file and files with no applicable rules have explicit coverage.
- Repeated scans yield same ordered canonical findings for same inputs.
- Full and changed scans agree for shared input file, policy and versions.
- Baseline: new/worsened block, unchanged/improved allowed, duplicates and ambiguous
  matches conservative, line shifts stable, missing/incompatible baseline fails.
- GitHub output escapes newlines/percent/control characters; SARIF positions map
  correctly and validate schema; JSON round-trips.
- Scanner never changes source, policy, Git status or baseline.
- Bounded concurrency/timeout tests prove child processes are terminated/reaped;
  stdout/stderr saturation does not deadlock; output limits are enforced.

## Rule quality requirements

For each rule: document ID, language, rationale, severity, positive examples,
negative examples, known limitations, suggested remediation and test fixture.
At least one intentional false-positive guard and one near miss. Do not claim
universal detection. Triage initially as warnings when uncertain. Promote only
after representative project scans and approval. Version the rule catalog.

## Performance and portability

Record fixture sizes, file counts, analyzer pins, platform, elapsed time and peak
memory during Phase 1. No invented latency SLA. Phase 2 measure incremental vs
full scans and assert correctness first. Set configurable operational limits
with conservative defaults, verified under stress tests. Phase 4 only introduce
cache after profiling; key by content + relative path (if relevant) + policy,
tool/rule versions and schema. Cache corruption falls back to fresh scan; cache
must not hide incomplete coverage.

## Security and governance

Treat PR contents, filenames, Git output, config and analyzer messages as
untrusted input. Validate boundaries, refuse traversal, don't run repo scripts,
pin artifacts and verify checksums, use minimal environment/permissions, avoid
secrets, preserve third-party licenses. Keep CI enforcement controls protected
from candidate changes. Do not send source externally; no telemetry.
Keep scans read-only; writing explicitly requested output is allowed and must
not overwrite source/config accidentally. Test collision and symlink handling.
Report discovered limitations honestly.

## Completion evidence

Each roadmap task records failing test before implementation, passing test
after implementation, fmt/clippy results, real-tool test results where affected,
and unresolved concerns. The CI job runs fmt, clippy, unit/integration tests and
rule tests as applicable. Once SourceGuard is ready, add its own enforced scan
without circular dependency on an unbuilt binary (build first, then scan).

## Release checks

Use a new destination under target and a clean checkout. With pinned
analyzers on PATH, Python 3.14.10 and rustc 1.100.1, run
`python3.14 tools/test_release.py target/release-check`. It builds twice
in distinct output directories, verifies SHA-256 and identical bytes,
extracts the archive, checks the installation files, and runs doctor
and check. The Rust workflow does this on Ubuntu pushes and retains
the native archive and checksum manifest for 14 days. The macOS matrix
entry remains disabled. Test Apple silicon locally.

Compare builds with the same sources, OS image, SDK, compiler distribution,
linker, Python and compression libraries. Cargo uses the locked graph
with build, source and dependency paths remapped. Packaging sorts members
and fixes tar ownership, permissions, timestamps and gzip metadata. No
cross-OS or cross-linker byte identity is promised.

To validate real reports, use a separate test environment with jsonschema
4.26.0 (MIT). Download the [OASIS SARIF schema](https://raw.githubusercontent.com/oasis-tcs/sarif-spec/d428b42f8d4770c02cad2978d55b17252462eb2b/sarif-2.1/schema/sarif-schema-2.1.0.json)
as `target/sarif.schema.json`. Verify SHA-256
`c3b4bb2d6093897483348925aaa73af03b3e3f4bd4ca38cef26dcb4212a2682e`.
Run `sourceguard check --format sarif >target/result.sarif`, then
`python -c 'import json,jsonschema; jsonschema.validate(json.load(open("target/result.sarif")), json.load(open("target/sarif.schema.json")))'`.
Schema validation is a development check. Scans never fetch schemas.

## Agent workflow

Run `cargo test --locked --test agent --test rules --test downstream`.
The [walkthrough](coding-agents.md) and the temporary Git replay share
checked examples. The tests run trusted Python fixture tests separately
from scanning, compare agent and terminal results, preserve the policy
digest and verify an invalid input blocks the full gate. The release
test checks the extracted guide and instructions. The Ubuntu Rust job
runs the replay and the independent quality job gates the entire checkout.

## Phase 4

Run the full suite with the updated Python lock. The packs, inheritance,
cognitive and cache integration targets exercise opt-in behavior. Run
the [performance harness](performance.md) separately in release mode.
Check fresh, cold and warm output equality before interpreting timings.
Never use a cached report as the required hosted gate.

## Phase 5

With the pinned analyzer environment run
`cargo test --locked --test mcp --test history --test organization`.
Use an independent MCP client to initialize a local stdio session, list
the seven tools, call each and compare structuredContent to its JSON text.
Use a fresh private temporary history directory for recording and deleting
test observations. Compare two equivalent scans, then change one metric.
Check live and saved organizational inputs, absent and damaged files,
mismatched pins, expired timestamps and missing prior evidence. Recheck
the standalone CLI and both required analyzer suites after each change.
