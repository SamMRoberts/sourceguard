# Architecture decision record

These ADRs define implementation defaults. Changes should document context, alternatives, decision, tradeoffs,
and migration/compatibility effect. Don't silently change an accepted contract.

| ADR | Decision | Rationale and consequence |
|---|---|---|
| 001 | Rust stable single-package CLI/library | Strong typing and distribution; avoid premature crate boundaries |
| 002 | Lizard and ast-grep as subprocesses | Reuse mature FOSS engines; separate dependencies and version pins; Python runtime needed for Lizard |
| 003 | SourceGuard owns policy and result schema | Consistent severities/thresholds across tools; requires reliable normalization and exit mapping |
| 004 | Default CCN >10 error, NLOC >60 / parameters >5 warnings | Reasonable initial guardrails for AI-generated code; calibrate on representative code, not universal quality truth |
| 005 | Immutable selected-file input, full selected functions | Reproducibility and correct staged scans; introduces snapshot cost |
| 006 | Fail closed on operational errors | Avoid false pass; installation/coverage failures need actionable diagnostics |
| 007 | Local-first deterministic reports; no LLM services | Identical engine in CI/local; static remediation is less contextual but predictable |
| 008 | Approved baseline only after core scanning | Prevent regressions without forcing all legacy debt fixes; identity matching conservative |
| 009 | Trusted CI policy separate from candidate source | Prevent trivial bypass via policy edits; requires governance and protected workflow |
| 010 | MIT license, FOSS-only dependency selection | Permissive distribution model; verify licenses before adopting dependencies |
| 011 | Defer cache, additional analyzers, MCP and UI | Core enforcement reliability first; avoid speculative infrastructure |

## Deferred decisions

- Select verified distribution strategy and CI policy protection based on
  repository ownership and GitHub settings.
- Name availability, package registry and trademark status are not verified.

## References

- Lizard: https://github.com/terryyin/lizard
- Lizard CLI: https://github.com/terryyin/lizard/blob/master/docs/cli.rst
- ast-grep: https://github.com/ast-grep/ast-grep
- ast-grep CLI: https://ast-grep.github.io/reference/cli.html
- ast-grep rule testing: https://ast-grep.github.io/reference/cli/test.html

## A1 — bootstrap

The existing LICENSE establishes MIT. Use the installed stable Rust 1.100
series as the initial minimum and test 1.100.0 in CI. Clap derive (MIT or
Apache-2.0) provides help, version and argument validation in the single
package. Cargo.lock fixes dependencies for builds and installs.

## A2 — strict policy

Serde with serde-saphyr 3 (MIT or Apache-2.0) provides duplicate-key
rejection by default and active maintenance. Enable deserialization only,
without filesystem includes. globset (MIT option) validates exclusion patterns.
thiserror and tempfile (MIT or Apache-2.0) support typed errors and isolated
fixtures. Keep built-in defaults independent of editable repository policy.

## A3 — analyzer boundary

Use CPython 3.14.10 in a dedicated venv, Lizard 1.26.2 and ast-grep
0.51.4. The Python and npm locks include package integrity hashes. Tools
run separately and are not redistributed. Use rustix (Apache-2.0 or MIT)
for nonblocking pipe reads and process groups, ctrlc (MIT option) for
signal notification and serde_json (MIT or Apache-2.0) for typed JSON.
A single process slot drains both pipes fairly without reader threads.
Default to 30 seconds and 16 MiB per stream per invocation, adjustable via
library Limits. These conservative bounds leave headroom over subsecond
version probes and the 200 KB saturation fixture. No latency SLA.
Python dependencies include pathspec (MPL-2.0) and Pygments (BSD-2-Clause), installed unmodified in the external environment.

## A4 — Lizard CSV

Use the csv crate (MIT or Unlicense) with typed fields and explicit row
width, termination, path and line validation. Keep policy out of the adapter.

## A5 — structural coverage

Embed reviewed YAML and pass it as inline rules with a private empty
configuration. Rule IDs are already canonical. Require the pinned entity
trace, since JSON matches alone give no evidence on clean files. Treat
trace changes as incompatible until the adapter is reviewed.

## A6 — single snapshot

Use NUL-delimited Git ls-files for the working tree, removing recorded
deletions separately so disappearing selected paths fail. Outside Git use
descriptor-relative directory walks. Open each component without following
links and compare file identity, size and change timestamps after copying.
Stage UTF-8 under synthetic basenames with original extensions in a private
directory. Keep a bounded reference copy and verify read-only files before
and after dispatch. No atomic filesystem transaction is assumed.

Bound enumeration to 100,000 entries and selection to 10,000 files, 2 MiB
each and 64 MiB total, with sequential batches of 256. This leaves headroom
over this repository while bounding argv, memory and subprocess concurrency.

## A7 — canonical report

Generate JSON Schema with schemars (MIT) and digest policy bytes with sha2
(MIT or Apache-2.0). The canonical result owns sorted findings and status.
Use trusted catalog messages for presentation and escape terminal paths.
A failed dispatch cannot establish complete coverage, so retain known scope
and versions but discard intermediate observations. New output destinations
use exclusive creation. CLI exit mapping applies after report writes.

## B1 — Git scope inputs

Use raw NUL-delimited diffs without rename detection so renames become
deletions and additions. Capture full destination object IDs directly from
the index or committed diff. Resolve base and HEAD once. The existing
snapshot path, encoding, size and coverage checks apply to all origins.
Disable optional locks, lazy fetch, external diffs, text conversion and
hooks. Use content-aware diff for unstaged edits to avoid false positives
from metadata-only changes. Fail closed on local clean/process filters.

### B2 — Required profile and annotations

Keep profile scope resolution in the application. The CLI provides a
restricted check command so a caller cannot accidentally apply a category
or file selector to the required gate. Keep annotation severity separate
from the policy decision. Omit byte columns from GitHub annotations.

### B3 — Explicit reviewed approvals

Keep the effective policy bytes identical across the creating and enforcing
profiles. Use an approval adjacent to the trusted configuration, with an
exclusive write for creation and bounded read for enforcement. Preserve
metric signature evidence internally. Compare identities in a pure module
before applying the same severity gate. Ambiguity earns no exemption.

### B4 — One snapshot and native archives

Convert validated byte columns to Unicode positions inside the snapshot
lifetime. Serialize SARIF from the same result used for GitHub output so
a second scan cannot change the gate evidence. Retain ordinary artifacts
with read-only repository access. Native archives include dependency
notices and analyzer locks. Install analyzers separately for the host
platform. Packaging uses the standard Python library outside the scanner.
The objc2 family omits license files from the crates. The included
[upstream notice](https://github.com/madsmtm/objc2/blob/d7d2fa23ceaa5e6096c923b081040e5d81b3b9df/LICENSE.md)
was identical at the four locked crate source revisions.

### C1 — Compact agent output

Project the evaluated result to one JSON object with a rule index. This
avoids repeating remediation prose while retaining every occurrence and
its effective severity. Keep control characters escaped in untrusted data
and omit raw diagnostics from the payload. The CLI exit mapping, policy
and canonical v1 report remain unchanged. Static guidance works offline.

### C2 — Shared rule reference and isolated regressions

Share static intent and guidance between policy results, agent output and
explanations. Resolve thresholds and severities from the validated policy.
Catalog discovery also works before init. Keep regression data in the
binary so installed commands test the exact shipped rules without loading
downstream ast-grep configuration. Updates require a reviewed rebuild.

### D1 — Reviewed pack releases

Give each embedded pack an independent release and exact dependencies in
src/packs.rs. A new release ships with reviewed YAML, stable typed IDs,
catalog guidance and snapshots in the binary. Changing detection requires
a new pin. Assign a new ID if the rule meaning changes. This requires a
rebuild but keeps repository data out of executable and plugin discovery.
The original three-rule baseline digest remains stable for existing
policies. Opt-in rules participate in the approval digest.

### D2 — Single-parent policy inheritance

A local SHA-256 pin gives every shared release an immutable identity.
One parent prevents competing merge orders. Every inherited setting
is mandatory and each layer can tighten the preceding minimum. Bounded
adjacent reads reuse the policy loader. Deployment supplies reviewed
files before the offline scan. Trust still starts with CI's protected
entry point. Existing standalone policy files and digests are unchanged.

### D3 — Cognitive complexity evaluation

Evaluated two MIT-licensed Python engines. Both can run separately from
the MIT Rust CLI. Neither adds Rust or TypeScript cognitive coverage.

- [Complexipy 9.0.0](https://pypi.org/project/complexipy/9.0.0/) shipped
  in November 2026 with native wheels for both targets, a Rust scorer
  and no additional Python runtime dependencies. The API supplies
  locations, scores, suppression control and parse failures. Seven fresh
  isolated CPython invocations on macOS arm64 scoring a five-line nested
  function took a median 29.5 ms including import. This excludes the
  separate version probe. Batch to amortize startup. Use the local API
  to avoid project discovery, cache writes and optional online features.
- [cognitive-complexity 1.3.0](https://pypi.org/project/cognitive-complexity/)
  last released in August 2022. The project describes an approximation.
  Its API expects Python AST nodes. We would need to enumerate functions,
  qualify names and recover source ranges ourselves. Rejected before
  timing due to that extra integration work and older release history.
  No relative speed or accuracy claim is made.

Select Complexipy as an optional subprocess with its own version, ranges,
coverage and observations. Tests verify flat and nested decisions,
suppression handling and malformed Python. Never infer equivalent
scores from Lizard or apply Python thresholds to untested languages.

### D4 — Opt-in whole-snapshot SQLite reuse

The [benchmark](performance.md) showed substantial repeated analyzer
cost even on three files. A whole-snapshot entry avoids partial coverage
merges and keeps concurrency unchanged. Local users can trade disk space
and exact-repeat dependence for measured warm-scan savings. CI and
approval creation remain fresh. Use rusqlite 0.44.0 and libsqlite3-sys
0.41.0 (MIT) with bundled public-domain SQLite 3.55.0 for consistent
behavior on both targets. The lock adds MIT-compatible build tools and
fallible iterators. Release packaging includes the crate notices. A C
compiler is needed to build the bundled library.

### E1 — Bounded stdio tools

Evaluated [rmcp](https://github.com/modelcontextprotocol/rust-sdk)
(Apache-2.0, official Rust SDK) and
[rust-mcp-sdk](https://github.com/rust-mcp-stack/rust-mcp-sdk)
(MIT, 1.x maintenance line for the negotiated protocol). Both offer
stdio and async handlers. Seven synchronous read-only tools need neither
an async runtime nor additional transports. Use existing Serde JSON and
the bounded process runner for the
[MCP tools subset](https://modelcontextprotocol.io/specification/2025-11-25/server/tools).
This keeps the locked dependency graph unchanged. We own negotiation,
framing and cancellation and must retest against an independent client
when changing the protocol. Authorization belongs to the launcher.

### E2 — Separate SQLite history

Reuse bundled SQLite with a distinct SGH1 database. Bind records to
the SHA-256 of the canonical checkout path. Moving or cloning a checkout
starts a separate series. A reused path denotes the same series, so use
a different storage directory when repurposing a checkout. Reject a
changed HEAD during recording. Save effective policy, exact releases,
selected rule YAML digest, versions, per-language distributions and the
canonical report. Reuse baseline comparison on disposable copies.
Only complete full results can establish resolution. Limit records to
8 MiB each and storage to 64 MiB. A checksum detects damage and cannot
authenticate an untrusted database. History never authorizes exceptions.

### E3 — Central policy and named local inputs

Run one selected ci policy across explicitly named directories or accept
compatible full reports from trusted producers. Preserve the stable v1
schema. Canonical reports lack timestamps and repository identity, so
their file times and operator labels are weaker evidence than history
exports. Never use aggregate output to grant baseline approval. Limit
hotspots to observed threshold violations and keep language and rule
labels. Avoid cross-language rankings. A prior report is optional, but
a requested trend must be available for aggregate success.
