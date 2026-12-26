# Policy, findings and baseline contract

Status: version 1 configuration. Configuration is versioned and shared by
local scans and CI. SourceGuard owns all gating decisions.

## Configuration example

```yaml
version: 1
analyzers:
  lizard:
    enabled: true
  ast-grep:
    enabled: true
languages: [rust, python, typescript]
rules:
  CC001: {max: 10, severity: error}
  FN001: {max: 60, severity: warning}
  PA001: {max: 5, severity: warning}
  AP-RUST-001: {severity: warning}
  AP-PY-001: {severity: warning}
  AP-TS-001: {severity: warning}
rule_packs: [common, rust, python, typescript]
exclude:
  - "**/generated/**"
  - "**/vendor/**"
  - "**/node_modules/**"
  - "**/target/**"
profiles:
  local:
    scope: repository
    fail_on: error
    baseline: off
  ci:
    scope: repository
    fail_on: error
    baseline: off
```

Quote YAML enum-like strings when required by the selected YAML implementation.
Version 1 requires the version field. Omitted sections inherit built-in defaults.
Rules and profiles replace whole entries by name. Both tools and common plus
each selected language pack are required. Phase 1 supports repository scope. The
baseline defaults to off until Phase 2 introduces baselines. After an approved
baseline exists, CI may set baseline: enforce. Required tools are enabled by
default; a category filter or explicit profile may narrow coverage, but the
required CI check must run both.

## Resolution and validation

- Config discovery: explicit --config, otherwise sourceguard.yml in resolved
  scan root. No implicit parent or home policy. Missing config is a configuration
  error; init writes non-overwriting defaults. Root is explicit or Git root.
- Resolve built-in catalog defaults, repository overrides, selected profile,
  then permitted CLI scope/output options. Thresholds and severity are policy,
  not arbitrary CLI override flags in CI. Profiles only override documented fields.
- Validate versions, structure, unknown/duplicate keys and rule IDs, positive
  thresholds (parameter count may be zero), severity values, profile names,
  glob syntax, paths and language/rule applicability before executing.
- Use inclusive allowed thresholds: metric == max passes; metric > max fails
  or warns. No rounding before evaluation. Rule severity is off/info/warning/error
  with fail_on warning or error. Off rules are recorded as disabled.
- File exclusions and rule pack selections are explicit and reportable.
  Approved exceptions are narrow, justified, optional expiry, and versioned;
  do not allow ad hoc in-source suppression initially. Review suppression support
  separately for any upstream default suppression behavior.
- Phase 4 adds versioned inherited policies; use pinned references and explicit
  precedence; repository cannot weaken organization-required gates. No network
  lookup during scans.

## Canonical report (version 1)

JSON represents a structured result, not terminal output. Proposed example
(synthetic; illustrative, not a measured finding):

```json
{
  "schema_version": 1,
  "status": "policy_failed",
  "scope": {"kind": "changed", "files_selected": 4},
  "policy_digest": "sha256:<hex>",
  "analyzers": [
    {"id": "lizard", "version": "<pinned>", "status": "complete"},
    {"id": "ast-grep", "version": "<pinned>", "status": "complete"}
  ],
  "coverage": {"eligible": 4, "processed": 4, "excluded": 0, "unknown": 0},
  "findings": [
    {
      "rule_id": "CC001",
      "analyzer": "lizard",
      "severity": "error",
      "path": "src/cluster.rs",
      "range": {"start_line": 84, "end_line": 162},
      "symbol": "create_cluster",
      "message": "Cyclomatic complexity 18 exceeds 10.",
      "metric": {"name": "ccn", "actual": 18, "maximum": 10},
      "baseline_state": "not_evaluated",
      "guidance": "Split independent responsibilities and simplify control flow.",
      "acceptance": "CCN <= 10; preserve behavior and passing tests."
    }
  ],
  "errors": []
}
```

Paths are normalized repo-relative UTF-8, with slash separators. If paths cannot
be represented faithfully, report an explicit input error rather than alias
them. Line numbers are 1-based, ranges inclusive by line; columns, when known,
are 1-based UTF-8 byte positions with exclusive end. Do not fabricate
unavailable columns or symbols. ast-grep's native positions are converted by the
adapter. Reports may include optional structured observations, per-engine
coverage details, exit status reason and toolchain/rule catalog digests.

Canonical status: passed, policy_failed, incomplete. Scope errors/configuration
errors can use an incomplete result with typed error codes when output format is
known. Stable ordering uses path/range/rule/symbol plus deterministic tie breakers.
Don't include volatile execution time in the stable results payload; separate
operational diagnostics/telemetry (local only). Findings contain no raw source
or unescaped analyzer terminal output by default. Define JSON Schema and version
migration tests during implementation. Additive optional fields are compatible;
breaking changes increment schema version.

## Baseline comparison (Phase 2)

An explicitly approved, versioned baseline records the existing eligible
violations from a complete repository scan with provenance, scope, policy and
analyzer version digests. Baselines are never modified by a scan.
Fingerprint identity combines canonical rule, repo-relative path, stable symbol
signature/occurrence where available and normalized structural context for
pattern findings, not line number alone. Do not use message text as identity.
Separate severity/metric values from identity to detect worsening. Test
overloads, repeated matches, file moves, and line shifts.

- New unmatched findings and worsening existing findings are evaluated normally.
- Unchanged or improved baseline findings are still visible but do not gate,
  unless policy explicitly requires them to gate.
- Worsening means increased metric value or severity; duplicate structural
  occurrences consume individual baseline entries (one-to-one matching).
- If identity is ambiguous, match conservatively (new finding); avoid silent debt
  forgiveness. File rename may appear as new unless uniquely reconciled.
- Resolved baseline entries are known only from complete comparable scope.
  A changed-files scan may never assert a global resolution.
- Missing, corrupt, incompatible or stale baseline in enforce mode is an error.
  Require reapproval on intentional policy/toolchain changes. Never auto-refresh.
- Baseline creation requires complete full scan and explicit destination;
  review and commit separately from its creation. No baseline of a failed scan.

Important: baseline approval plus policy/rules/toolchain review in protected CI
is necessary to prevent pull requests from simply relaxing the quality gate.
