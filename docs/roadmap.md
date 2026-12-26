# Implementation roadmap

Status: A1–A7, B1–B4, C1–C3, D1–D4 and E1–E2 implemented. See [verification](verification.md). Follow tasks
in order, delivering one reviewed acceptance-tested increment at a time. P0 is
the functional MVP across Phases 1–3; P1 hardening/extensibility follows, then P2.
Do not begin later phases merely because earlier work is difficult.

## Phase 1 — Core scan engine (P0)

| ID | Increment | Acceptance |
|---|---|---|
| A1 | Bootstrap Rust CLI/lib, docs, format/lint/test CI | Binary help/version work; Cargo.lock committed; fmt, clippy, tests green |
| A2 | Domain models, validated config, init | Typed findings/rules; config unknown/duplicate keys rejected; init non-overwriting |
| A3 | Toolchain spike, doctor, process runner | Actual exact Lizard/ast-grep versions pinned; proven machine formats and exit semantics; missing tools/timeouts fail; bounded process streams |
| A4 | Lizard adapter | Real fixture scans CCN/NLOC/parameters and locations; metric thresholds handled by policy |
| A5 | ast-grep adapter + starter pack | Real Rust/Python/TS applicable rule hits and clean examples; positive/negative tests; capability matrix |
| A6 | File scope, immutable snapshot, dispatcher | Both tools consume same eligible bytes; exclusions and coverage tested; scoped category scan reported |
| A7 | Policy evaluation and outputs | Terminal + JSON; stable result schema/ordering; thresholds and exit contracts proven end-to-end |

**Exit gate:** Build/install locally on macOS and Linux, scan a small multi-language
fixture with both real analyzers, verify a clean pass, a deterministic policy
failure, and an incomplete failure. A quality gate without both tools is not MVP.

## Phase 2 — CI/CD enforcement (P0, baseline P1)

| ID | Increment | Acceptance |
|---|---|---|
| B1 | Git-aware scopes | changed/staged/base semantics from CLI doc validated with temporary repos |
| B2 | Profiles/check and GitHub reporting | Same evaluation locally/CI; annotation escaping; sample workflow blocks violations and tool errors |
| B3 | Baseline | Approved complete baseline; unchanged/improved allowed; new/worse fail; incompatibility fails |
| B4 | SARIF and release packaging | SARIF validates, job output retained; reproducible release binary and pinned tool install instructions |

**Exit gate:** Required-check-ready GitHub workflow using trusted policy, tested
on actual hosted Linux/target macOS environment as applicable; no paid service
required. Initial release documents known analyzer coverage and installation.

## Phase 3 — Coding-agent integration (P0)

| ID | Increment | Acceptance |
|---|---|---|
| C1 | Agent-optimized report | Stable compact findings, remediation, acceptance criteria; no LLM/API |
| C2 | Explain rule and rules test commands | Catalog lookup and real ast-grep rule tests; invalid rule ID fails clearly |
| C3 | Downstream AGENTS.md integration | Example developer workflow: implement, scan, refactor, test, full gate; agent and human receive same policy outcomes |

**Exit gate:** An agent can use a local scan to remediate a known finding
without bypassing policy; subsequent full CI scan passes.

## Phase 4 — Extensibility (P1/P2)

| ID | Increment | Acceptance |
|---|---|---|
| D1 | Versioned reusable language/framework packs | Tested rule metadata; explicit support and version migration |
| D2 | Policy inheritance | Pinned local/approved shared rules; protected minimum rules cannot be weakened |
| D3 | Additional analyzer adapters | Evaluate FOSS cognitive complexity engine; preserve adapter boundary and metric provenance |
| D4 | Cache and performance | Profile first; optional SQLite cache with validated keys; cached results equal fresh scan |

**Exit gate:** Versioned packs and protected local inheritance work offline,
the optional cognitive adapter has real fixture evidence, and repeated
scans with and without caching agree. See [benchmark results](performance.md)
and [verification](verification.md).

No expansion into unsupported languages or new analyzers without proven
coverage/reliability. Do not replace the required Lizard/ast-grep adapters.

## Phase 5 — Advanced integration (P2)

| ID | Increment | Acceptance |
|---|---|---|
| E1 | MCP server (optional) | Same core read-only scan engine; structured results, limits and authorization |
| E2 | Historical quality trends | Explicit local/CI artifacts; comparable policy/tool version context |
| E3 | Organization reports | Aggregate without uploading source; optional, no SaaS dependency |

## Original Phase 1 delivery guidance

Start with A1 alone, then proceed A2–A7 individually using their acceptance
criteria. Require failing behavioral tests before implementation, rerun all
applicable checks, update docs, and stop/report if pinned real-tool compatibility
fails. Commit each completed task only when authorized. Defer Git baselines,
agent-specific formatting, MCP and dashboards until their respective phases.
