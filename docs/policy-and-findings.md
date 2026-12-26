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
each selected language pack are required. Profiles select repository, changed or staged scope.
The ci profile requires repository scope. Explicit scan selectors override
profile scope. A base reference must be given explicitly on the CLI. The
baseline defaults to off. Enforcing profiles specify baseline: enforce and
baseline_file in the reviewed policy. Required tools are enabled by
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

The [v1 schema](report-v1.schema.json) is generated from the result types.
Compare it with `cargo run --locked --example schema`. The schema regression
test checks that it stays synchronized. Consumers reject unsupported versions.
Optional additions are compatible within v1.

A complete report records repository or explicit scope, category, selected
profile and gate, the SHA-256 digest of built-in defaults, a NUL separator
and policy file bytes, excluded globs, rule packs and disabled IDs. The
profile is separate from the digest. The scope's empty flag distinguishes
zero eligible inputs. Coverage counts files by language and reports unknown,
unconfigured, excluded and zero-byte files separately.

Each engine reports its verified version, applicable count, submitted count
and evidence. A limited scan labels the other engine `not_selected`.
Both tools are version-checked. Disabled rules affect evaluation, so the
engine may still receive files with no applicable active rules. Its status
then reads `not_applicable`. Submitted files without function rows are
not proof of Lizard coverage. A failed dispatch discards partial findings
and marks selected engines incomplete with unknown submission counts.
Early failures can omit unavailable provenance. Errors use stable codes
with separate messages. With baseline off, findings use `baseline_state: not_evaluated`.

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
or unescaped analyzer terminal output by default. Breaking changes increment the schema version.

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

### Approval workflow

Define both profiles up front as in the [README](../README.md). Use
`baseline create --profile local --output approved.json` with a repository
profile whose baseline is off. Only findings below that profile's failure
level can be recorded. Existing destinations are rejected. Separately review
and protect the file, policy and workflow together. Approval is a repository
review decision. The internal SHA-256 checksum detects accidental changes
and provides no authentication against an editor who can recompute it.

An enforcing profile must name a sibling JSON file via `baseline_file`.
Symlinks, paths with directories and files over 16 MiB are rejected. The
versioned file records full passing scope, policy digest, tool versions
and digest, embedded rules digest, and individual entries with path, rule,
severity, actual value and fingerprint. Any policy edit, including whitespace
or profile changes, requires reapproval. Use a new output path and review
the proposed replacement separately. No scan refreshes this file.

Fingerprints hash path, rule and Lizard symbol and long signature when
available. Structural hits include matched snapshot text normalized to LF.
A different signature or file path counts as new. Repeated equivalent
matches consume entries individually. Multiple possible owners or duplicate
signatures are ambiguous and count as new. A structural-only scan lacks
function context and can report additional new hits. JSON states are
`new`, `worsened`, `unchanged`, `improved` or `not_evaluated`. Only
unambiguous, complete full comparisons include `baseline_resolved`, the
number of unconsumed entries. Missing or invalid approval exits 2.

## Versioned rule packs

The built-in names common, rust, python and typescript remain fixed aliases
for their respective 1.0.0 releases. Each language requires common@1.0.0.
Use exact pins for new packs. For example, a Python project can use

```yaml
version: 1
languages: [python]
rule_packs: [common@1.0.0, python@1.0.0, pytest@1.0.0]
rules:
  AP-PYTEST-001: {severity: error}
```

pytest@1.0.0 requires Python and python@1.0.0. It adds one warning by
default. Rules outside the selected catalog, unknown versions, missing
dependencies and overlapping IDs fail configuration. Pack order has no
precedence. Reports preserve the configured names. Use `explain` to see
the exact owning release. Update consumers with closed rule ID lists
before opting into a new pack.

To migrate, install a scanner with the reviewed release, replace the
specific pin and any required dependencies, run `rules test`, inspect
`rules list` and compare full reports. Any policy edit requires a new
baseline review. No implicit upgrades or network lookups occur.

## Shared policies

Distribute the same reviewed YAML file alongside each repository's policy
or stage both in a trusted directory outside the candidate. Compute the
parent pin with `shasum -a 256 org.yml`. It covers the exact file bytes.
For example, create org.yml with `printf 'version: 1\n' > org.yml` in an
empty directory. A sourceguard.yml that lowers the CCN maximum to 8 is

```yaml
version: 1
extends:
  file: org.yml
  sha256: "09bfcc6a14b83e2192b8673677725c84883ee9cd0c70e45c9ec09daa8f2b2847"
rules:
  CC001: {max: 8, severity: error}
```

Run `sourceguard policy` for a JSON view with parent names and pins ordered
from oldest to nearest, effective settings and the digest used in reports.
Use `explain CC001` for the effective threshold and remediation. This
inspection view is separate from the input YAML format.

1. Resolve the oldest v1 document over built-in defaults as usual.
2. Apply each child in order. Omitted entries inherit. Replace whole
   named rules only with equal or lower maxima and equal or higher
   severities. A stricter setting on one axis cannot offset relaxing
   another. Existing profiles may move fail_on from error to warning.
   Keep scope, baseline and approval filename identical.
3. All other settings are protected, including the set of rules and
   profiles. A child cannot specify exclusions, languages, packs or tools.
   Conflicts fail before tool discovery, even for unused profiles.

Use one parent per file, eight documents maximum including the leaf,
each at most 1 MiB. Use adjacent regular .yml or .yaml files with ASCII
letters, digits, dots, hyphens and underscores. Symlinks, traversal,
cycles, missing parents and stale or missing pins fail closed. Use
`config::load` for inheritance. In-memory `parse` has no file context.

Changing an ancestor requires updating pins through the leaf and reviewing
any baseline again. The original policy digest algorithm binds the entire
chain through these pins. Protect the leaf, workflow and approvals in CI.
A user able to replace the trusted entry point could remove inheritance.
Use `check --config /trusted/sourceguard.yml` with the reviewed chain.
