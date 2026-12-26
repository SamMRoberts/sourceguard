# Phase 1 verification log

The Rust gates for each entry are rustfmt check, Clippy across all targets and
features with warnings denied, and locked tests across all targets and features.

- A1. The empty binary failed the help/version integration test. Clap now
  supplies both commands. Rust gates run locally on macOS, with Linux and
  macOS jobs defined in the Rust workflow.
- A2. Initial tests exposed absent init and domain APIs, then explicit nulls
  incorrectly inheriting defaults. Rust gates cover strict config validation,
  catalog defaults and non-overwriting creation.
- A3. Doctor initially failed as an unknown command. Rust gates now cover
  exact real analyzer probes, missing and mismatched tools, stream saturation,
  limits, timeout, process group cancellation and reaping. Manual format
  probes and exit observations are in analyzers.md.
- A4. The missing Lizard module failed the new contract tests. Rust gates
  now include pinned live metrics compared with generated CSV, missing files,
  malformed and unmapped rows, CSV quoting and suppression rejection.
- A5. Tests first reported missing rules and adapter. The initial TypeScript
  matcher missed empty blocks. All three rule suites now pass with committed
  snapshots. Rust gates include live hits and clean scans, UTF-8 normalization,
  empty files, suppression and malformed report rejection.
- A6. Missing scope and dispatcher APIs failed first. A race test exposed
  silent acceptance of a vanished input. Rust gates cover that regression,
  Git ignored/tracked/deleted files, explicit coverage, symlinks, invalid
  names, and both real tools observing the original bytes after a rewrite.
  macOS rejects creating invalid UTF-8 filenames, so test the Git byte
  boundary everywhere and the invalid directory entry on Linux.
- A7. Scan tests first failed with an unknown command and absent schema.
  Additional red tests caught missing failure provenance and a platform
  where a missing program returned 127 instead of a spawn error. Executable
  validation now happens before spawn. The first self-scan flagged four
  functions over CCN 10. Refactoring separated process setup, version
  checks, policy validation and report formatting without changing limits.

## Phase 1 exit gate

Built and installed with `cargo install --locked --path . --root <private-dir>`
on native macOS arm64 and in a local Docker Linux x86_64 environment
(Debian bookworm under emulation). Rust 1.100.1, CPython 3.14.10,
Lizard 1.26.2 and ast-grep 0.51.4 were used. Both installations passed
the following checks with JSON output.

1. Copy tests/fixtures/metrics into a temporary root (3 files, 249 bytes).
   Use a version 1 policy with defaults. Expect exit 0 and no findings.
2. Set CC001 maximum to 1 with severity error in the fixture policy.
   Expect exit 1, one finding per file in path order and identical JSON
   bytes on a second run.
3. Replace sample.rs in that copy with a function preceded by a Rust
   comment containing the ast-grep suppression marker. Expect incomplete
   with exit 3 despite the other files exceeding their thresholds.

| Local platform | Clean elapsed | Repeated failure elapsed | Incomplete elapsed | Peak child RSS |
|---|---:|---:|---:|---:|
| macOS arm64 | 0.591 s | 0.385 / 0.391 s | 0.379 s | 36,028,416 bytes |
| Linux x86_64 | 0.700 s | 0.721 / 0.704 s | 0.575 s | 32,236 KiB |

Single local observations using a monotonic clock and the high-water
mark from Python getrusage(RUSAGE_CHILDREN) across the runs. RSS is not
a sum of concurrent processes. No performance guarantee is implied.
The Linux release test suite and the three rule snapshot suites also passed.

## Phase 2

- B1. Phase 1 revalidation passed all 32 tests and both installed-binary
  smoke runs. New Git tests initially failed on unknown options. Subsequent
  tests caught identical rewrites and a missing filter guard. Real Git
  fixtures cover unborn HEAD, index/worktree divergence, renames, deletions,
  unusual paths, ignored/untracked files, merge bases and shallow history.

  Additional Git cases verify structural findings on committed/index blobs
  against different working bytes and reject symlink destinations in both
  scopes. In three local macOS arm64 debug runs per scope, median wall
  time was 0.577 s for 31 repository inputs and 0.528 s for 9 changed
  inputs on the B1 worktree. Repeated JSON agreed within each scope.
  Findings for shared paths and the policy digest agreed across scopes.
  These measurements are observations, not a guarantee.

- B2. Tests initially failed on the missing check subcommand and profile
  scopes. CLI tests compare scan and check JSON, verify warning gates,
  annotation escaping and failures for missing tools and rejected inputs.
  Git fixtures exercise profile defaults and explicit overrides.
  All 47 Rust tests, fmt, Clippy, rule tests and both self-scans passed.
  The Ubuntu quality workflow runs the pinned check tests before scanning
  candidate data. Its evaluation step directly returns the CLI exit status.

- B3. Six integration tests first failed on unavailable creation and
  enforcement. A further test caught missing comparison labels in human
  output. Real tools cover shifted functions, overloads, ambiguous names,
  repeated structural matches, changed signatures, file moves, full versus
  partial resolution, corrupt or missing approvals, and exclusive creation.
  The severity test exercises worsening even when a metric improves.
  All 57 Rust tests, fmt, Clippy, rule tests and self-scans passed. A
  disposable external approval matched all 163 self-scan warnings. The
  repository policy and baseline defaults were unchanged.

- B4. CLI tests failed first on the missing SARIF format and companion
  option. Tests cover Unicode columns, encoded paths, staged bytes, metrics,
  deterministic output, policy failure, incomplete scans and exclusive
  output. Release verification initially failed on the absent packager.
  The first Linux packaging fixture also omitted AGENTS.md. Include the
  complete packaging inputs when testing from an isolated copy.
  All 61 Rust tests, formatting, Clippy, 15 rule cases and repository
  gates passed. JSON and SARIF validation covered real reports including
  incomplete and policy-failed SARIF runs. Local macOS arm64 and Linux
  x86_64 each produced byte-identical archives across two independent
  builds. Both extracted binaries passed the Phase 1 fixture matrix.
  A fresh macOS install used the bundled analyzer locks. The Ubuntu
  [release run](https://github.com/SamMRoberts/sourceguard/actions/runs/51968915224)
  also built twice and its downloaded archive passed SHA-256 verification.
  The hosted macOS runner remains disabled by request. The Phase 2 gate
  is ready for repository owners to require. Branch rules and public
  release publication are outside this implementation.

## Phase 3

- C1. Revalidated all 61 existing Rust tests, rule snapshots, both profiles,
  schemas and both installed Phase 2 binaries on the Phase 1 fixture matrix.
  Agent CLI and baseline visibility tests failed first on an unknown format.
  The unsupported-format regression now uses XML. Tests compare all six rules
  with v1 JSON, repeat output, exercise escaped data and compare exits across
  all five formats. The first agent self-scan reported CC001 at 14 in the
  renderer. Replacing manual map writes with a typed Serde projection brought
  it to 3 against the unchanged maximum of 10. The self-scan then passed.

- C2. CLI tests first failed on unrecognized commands and the regression
  adapter was absent. Real pinned tests now exercise all six explanations,
  effective policy overrides, invalid operations and all 15 structural cases.
  Altering a snapshot in the private test copy failed with the Rust rule ID.
  Removing successful stdout also failed. Self-scans identified overly
  complex reporting, validation and test cases. Shared catalog descriptions,
  separate result verification and independent policy tests addressed them.

- C3. The downstream tests failed first on missing instructions. The archive
  test independently reported the missing template. In a disposable Git
  project the locally installed C2 CLI identified AP-PY-001 on lines 4–5
  of counts.py. Both the terminal and agent changed scans and the full
  check exited 1. Returning None explicitly kept both behavior tests green.
  Changed, staged and full checks then exited 0 with both analyzers and
  the original policy digest. The automated replay also verifies incomplete
  input exits 3 in both views. The C1 renderer fix passed the subsequent
  [hosted full gate](https://github.com/SamMRoberts/sourceguard/actions/runs/51971111597).

## Phase 4

- D1. Before changes, all 73 existing tests passed with both tools and
  both self-scan profiles. New pack tests failed on the missing release
  and rule, and ast-grep reported the missing pytest configuration.
  The tests now cover exact pins, dependency and ID conflicts, metadata,
  opt-in gating, coverage counts and repeatability. Initial self-scans
  caught three functions at CCN 11. Separating identity, membership and
  override validation restored the original gate. Formatting, Clippy,
  locked tests, 20 real rule cases, JSON and SARIF schema validation and
  repeated local and CI profile scans passed.

- D2. Tests first failed on unrecognized inheritance, the absent policy
  command and missing cycle diagnostics. Two independent roots produced
  identical reports from a three-layer policy. Pin changes, depth, invalid
  references and rule and profile weakening are covered. All 80 tests,
  formatting, Clippy, real rule suites, schema checks and repeat self-scans
  passed. The documented example resolved to CCN 8. Compared with the
  installed Phase 3 binary, clean, violating, incomplete and approved
  legacy fixtures produced identical output in all five formats.

- D3. The new CLI fixtures initially rejected the unknown cognitive
  rule. A later duplicate-definition test exposed an unsafe baseline
  match. Repeated symbols now receive no exemption. All 86 tests,
  formatting, Clippy, pinned rule cases, schema validation and repeated
  self-scans passed. A fresh macOS venv installed the hash-locked wheels.
  The five-format Phase 3 comparison still passed for all four cases.

- D4. The [initial profile and final benchmark](performance.md)
  measured full and changed scans, subprocess costs and peak memory.
  The cache tests first failed on the unrecognized option. A subsequent
  foreign database test exposed missing application ID validation.
  All 93 tests, formatting, Clippy, pinned rule suites and schemas
  passed. Tests include content, path, versions, rule YAML, policy,
  category and schema invalidation, corrupt rows and files, missing
  approvals, incomplete analysis and bounded eviction. All five renderers
  produced identical fresh and warm self-scan output for local and CI
  profiles, changed files and an opt-in cognitive policy. The Phase 3
  fixture comparison passed again. Two independent macOS arm64 release
  builds produced identical archives and the extracted CLI passed doctor
  and check.

## Phase 5

- E1. All 93 earlier tests passed before implementation. New tests
  initially failed on the missing mcp command. The first self-scan
  flagged the JSON-RPC handler at CCN 13. Separate envelope validation
  and method dispatch restored the gate. All 97 tests, fmt, Clippy,
  direct and bundled rule suites, JSON and SARIF validation and repeat
  local and ci self-scans passed. The Python MCP SDK 1.30.0 negotiated
  2025-11-25 and called all seven tools with matching text and structured
  data. Its own Python initially shadowed the analyzer venv and correctly
  produced incomplete. All five previous renderers matched the starting
  binary on clean, violating and incomplete fixtures.

- E2. New tests first failed on the missing history command. The first
  self-scan found three functions over CCN 10. Separate evidence capture
  and command handlers restored the gate. All 101 tests, formatting,
  Clippy, real rules and analyzers, schema checks, repeat self-scans,
  the 15-case Phase 4 comparison and all seven MCP calls passed.
  Two full repository records agreed on metric distributions and had
  zero new, worsened or resolved findings. Fixtures cover policy failures,
  partial and incompatible scans, commit identity, damaged rows, retention,
  checkout isolation and deletion. Ordinary checks ignored corrupt history.

- E3. Tests first failed on the missing organization command. An
  additional failing fixture caught a missing previous report hiding
  the current policy failure. Trend errors now preserve current results.
  Separating policy validation, command routing, projection and human
  rendering resolved the initial CCN findings. All 106 tests, formatting,
  Clippy, real analyzer and rule tests, deterministic scans, schema
  validation, MCP client calls and the Phase 4 comparison passed.
  Both a live self-scan and saved JSON compared against an E2 export.
  Mixed repositories, stale and partial results, malformed coverage,
  incompatible tools, labels and Markdown escaping have fixture coverage.
