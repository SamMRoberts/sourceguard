# Analyzer adapters and rule coverage

Status: Phase 1 adapters implemented. Required engines: [Lizard](https://github.com/terryyin/lizard)
and [ast-grep](https://github.com/ast-grep/ast-grep), both MIT licensed.
Upstream references: [Lizard CLI](https://github.com/terryyin/lizard/blob/master/docs/cli.rst),
[ast-grep scan](https://ast-grep.github.io/reference/cli/scan.html),
[ast-grep test](https://ast-grep.github.io/reference/cli/test.html).

## Toolchain contract

The checked-in manifest and package locks pin tested releases and hashes. SourceGuard must detect missing/incompatible tools
and report install guidance. Never download tools during a scan. A documented
bootstrap/install step may fetch pinned binaries/packages. Lizard is installed
in an isolated Python environment; do not rely on arbitrary global packages.
Resolve executable paths from documented options or the trusted environment.
Record versions in each report. Check licenses/notices when distributing bundled binaries.

## Lizard: quantitative observations

Run Lizard on explicit selected files or a controlled snapshot directory. Prefer
its machine-readable CSV function output after validating the precise CLI flags,
columns, encoding and exit semantics against the pinned version. Do not parse
the formatted human table. Use a proper CSV reader; paths and symbols may contain
commas, quotes or spaces. If CSV omits required positions, use a documented XML
format or a versioned, tested Python adapter using Lizard's public API; maintain
the subprocess boundary.

Collect, at minimum, file, function/symbol, start/end line, cyclomatic complexity
number (CCN), non-comment lines of code (NLOC) and parameter count. Optional token
count is informational. NLOC is not total physical lines. Lizard is approximate;
its decisions vary by language. Do not claim complete CFG semantics or cognitive
complexity. Treat function boundaries and language support as verified by fixtures.

Run with neutral thresholds or explicit warning handling so the wrapper receives
all metrics rather than only threshold failures. SourceGuard owns thresholds.
Lizard returns nonzero when its own warnings exist; a nonzero status can only be
accepted if the pinned adapter contract and parsed output prove expected warning
behavior. Crashes, missing inputs, malformed reports, ambiguous exits or partial
results are incomplete scans. Test with a known violation and an invalid input.

## ast-grep: structural findings

Use the pinned CLI's scan mode, explicit config/rule selection and structured JSON
output (not interactive mode or fixes). Verify output style, metadata behavior and
exit statuses in adapter tests. Capture rule ID, message, severity, relative path,
range, and optional remediation metadata; ensure line/column conventions are
converted into the canonical format. A rule match is not itself an execution
failure; distinguish expected findings from execution or parsing errors.

Use declarative YAML rule packs only, no arbitrary executables. An example rule
(candidate; validate in ast-grep tests before shipping):

```yaml
id: rust-unchecked-unwrap
language: Rust
severity: warning
message: Review unchecked unwrap; prefer explicit error handling.
rule:
  pattern: $EXPR.unwrap()
```

This syntax match does not resolve the receiver's type, macro expansion, or prove
a panic. Start as a warning, review legitimate usages and test-context policy.
Do not suggest a universal rewrite. SourceGuard maps upstream rule IDs to stable
canonical IDs. Ensure rule filtering does not omit enabled rules; effective
severity is applied by SourceGuard, not inferred solely from ast-grep's exit status.

## Initial rule catalog

| Canonical ID | Engine | Default | Rule definition |
|---|---|---|---|
| CC001 | Lizard | error | CCN > 10 |
| FN001 | Lizard | warning | NLOC > 60 |
| PA001 | Lizard | warning | parameter count > 5 |
| AP-RUST-001 | ast-grep | warning | unchecked unwrap expression, heuristic |
| AP-PY-001 | ast-grep | warning | exception handler with only pass, heuristic |
| AP-TS-001 | ast-grep | warning | empty catch block, heuristic |

Candidate later rules: deep nesting, excessive logical operators, prohibited APIs,
blocking calls in syntactically identifiable async contexts, unclear catch-all
handlers and project-specific boundary violations. Each needs a documented
meaning, language scope, false-positive examples and regression fixtures before
shipping. Do not claim ast-grep YAML can calculate aggregate metrics without
additional logic. Default catalogs are versioned and never silently change in CI.

## Capability and coverage

Maintain a matrix of tested language × metric/rule. Start with Rust, Python and
TypeScript fixtures; the effective file extension/language map must be explicit
(e.g., TSX is separate until tested). An enabled analyzer may have no applicable
checks for a file; report not-applicable, not success or skip due to error.
Unknown extensions outside the configured source scope are counted separately.
If a configured language lacks a required analyzer/check, fail configuration or
mark scan incomplete. Zero functions can be legitimate for some source files;
check that the file was actually processed where the adapter can prove it.
If an engine cannot prove coverage, record that limitation and qualify supported
claims; do not fabricate per-file coverage from empty matches.

## Process and input safety

- Explicit argv; no shell string concatenation; no execution of scanned code.
- Bound workers, deadlines, stdout/stderr sizes; capture both streams concurrently.
- Terminate and reap processes on timeout/cancellation; isolate process trees as
  supported by the platform. Limits are operational errors, never clean scans.
- Use controlled working directory, explicit rule paths and minimal inherited
  environment. Never auto-load plugins, repository scripts or unreviewed config.
- Resolve snapshot paths under scan root; reject escaping symlinks, path traversal,
  and invalid output ranges. Redact secrets/raw source from logs by default.
- Use generated fixture/golden outputs per pin, and upgrade tools only in reviewed
  changes that run all adapter and rule regressions.

## Phase 1 pin probes

See [installation](../README.md) and [manifest](../tools/versions.json).
Use the virtual environment's Python with isolated mode and bytecode writes
disabled. Lizard CSV emitted 11 fields (NLOC, CCN, tokens, parameters,
length, location, path, name, long name, first line, last line). Even
`--csv -C 0` returned 0 for a one-function fixture. Missing input returned
0 with empty stdout. Require independent input checks and reject nonzero.
ast-grep scan compact JSON gave an array, zero-based positions and byte
offsets. A warning matched with exit 0. Error severity returned 1 with
diagnostics. Ship warning rules only and gate in SourceGuard. Missing input
gave 0 with stderr and an empty array. Reject unexpected diagnostics.

### Lizard fixture provenance

From tests/fixtures/metrics with the pinned venv, run
`python -I -B -m lizard --csv sample.py sample.rs sample.ts` to reproduce
tests/golden/metrics.csv. All three choose functions have CCN 2 and two
parameters. NLOC and inclusive lines are 4 (1–4) in Python and 6 (1–6)
in Rust and TypeScript. The adapter also passes --no-gitignore and accepts
only explicit snapshot basenames. CSV cannot prove per-file processing for
files without rows. Reject possible upstream `#lizard forgive` directives
conservatively, including marker text inside literals.

## Catalog v1 capability matrix

| Language | CC001 / FN001 / PA001 | Structural rule (warning) | Example and counterexample | Limits and response |
|---|---|---|---|---|
| Rust .rs | CCN, NLOC, parameters | AP-RUST-001 | `x.unwrap()` vs `x.unwrap_or(0)` | Receiver type unknown. Review panic assumptions, handle missing values or propagate errors where appropriate. Test code can match. |
| Python .py | CCN, NLOC, parameters | AP-PY-001 | `except: pass` vs `except: raise` | Pass-only handlers can hide failures. Check intent, narrow exceptions or handle them. Deliberate ignores can match. |
| TypeScript .ts | CCN, NLOC, parameters | AP-TS-001 | `catch {}` vs `catch { throw e }` | Whitespace-only blocks can hide failures. Review recovery or propagation. Commented blocks and TSX are outside this rule. |

Run `ast-grep test -c sgconfig.yml` for the corresponding language file in
rule-tests and its snapshots. Reproduce tests/golden/patterns.json from
tests/fixtures/patterns with
`ast-grep scan -c ../../../sgconfig.yml --json=compact -j 1 hit.py hit.rs hit.ts`.
The adapter uses the same embedded YAML, explicit private config and
`--inspect entity`. Require all selected structural rules, per-file language and application
counts or a verified zero-byte file, and matching totals. Convert byte offsets
to one-based byte columns and check native character positions and match text.
Conservatively reject `ast-grep-ignore` marker text, including literals.

## Bundled regression command

`sourceguard rules test` stages the embedded scan YAML, reviewed config,
four fixture files and their committed snapshots in a private directory.
It runs `ast-grep test -c sgconfig.yml --color never` through the bounded
runner. With 0.51.4, each suite prints a PASS record with five dots.
A changed snapshot produced a FAIL record and a nonzero status. Require
success, empty stderr, all four complete PASS records and the matching
summary. Only trusted IDs are reported. Review the fixture count and
output contract when adding cases or upgrading the pin. Continue running
the direct command in the trusted checkout alongside this installed check.

## Optional pytest pack

AP-PYTEST-001 (warning, Python .py) matches `pytest.raises(Exception)`.
An unrelated failure can satisfy a broad test assertion. Prefer the
expected exception such as `pytest.raises(KeyError)` and test that other
exceptions propagate. Deliberate broad assertions and a shadowed pytest
name can match. Aliases and calls with additional arguments are outside
this pattern. See rule-tests/pytest.yml for the five pinned cases.
No test framework is imported or executed. The adapter checks the exact
number of rules applied per file and counts applicable files once.

## Python cognitive complexity

Enable the optional Python pack alongside the required packs. For example

```yaml
version: 1
rule_packs: [common, rust, python, typescript, python-cognitive@1.0.0]
rules:
  CG001: {max: 15, severity: warning}
```

The example shows the pack default. Use a positive maximum. Python and
python@1.0.0 are dependencies. The analyzers map still describes the two
required tools. Enabling CG001 adds Complexipy to doctor, full checks
and complexity scans. Off disables it. Update consumers with closed
engine or ID lists before opting in.

CG001 uses Complexipy 9.0.0 function scores, reported as
`cognitive_complexity` with analyzer `complexipy`. Two nested ifs score
3 versus 2 for two sequential ifs in the fixture. Review nesting and
simplify decisions where appropriate. Complex branching may be justified.
Scores are engine specific and distinct from CCN. Nested definitions may
contribute to their enclosing function. Module-level logic is excluded.
Only .py inputs are supported. No Python inputs gives not_applicable and
an antipattern-only scan reports not_selected.

An isolated Python subprocess imports the pinned package from the venv.
An embedded bridge calls code_complexity on UTF-8 snapshot text with
no_ignore=True and with_plans=False. It never imports repository modules.
Each file must produce one ordered JSON row, even without functions.
Invalid input, diagnostics, malformed rows, missing files and impossible
ranges fail dispatch. The normal timeout, batch and stream bounds apply.

Approvals bind the optional tool version through the toolchain digest.
CG001 compares path, symbol and function source with normalized newlines
and trailing whitespace removed. A line shift can match. A body edit
requires fresh review even if the score improves. Duplicate names in
one file are ambiguous and receive no exemption.
