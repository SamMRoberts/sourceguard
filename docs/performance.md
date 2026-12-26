# Repeated local scans

Use a dedicated, trusted directory outside the checkout, owned by your
user with no group or other permissions. For example, from the project
root with a system temporary directory outside the project, run

```sh
cache=$(mktemp -d)
sourceguard scan --cache-dir "$cache" --format json
sourceguard scan --cache-dir "$cache" --format json
```

Keep the directory private. Observations include paths, symbols,
signatures, metrics and match metadata. Treat the cache as sensitive.
Checksums detect accidental corruption. They cannot authenticate data
against someone who controls the directory. Never import an untrusted
cache. Use a fresh directory to recover from persistent damage. Omit
the option to force fresh analysis. Neither check nor baseline creation
accepts this option. A warm scan verifies tool versions but cannot test
current analyzer execution beyond those probes.

## What gets reused

A hit reuses a complete set of validated observations for the same
selected paths and bytes. A single changed file invalidates the entire
entry. Keys bind the ordered path and content hashes, category, profile,
effective serialized policy including parent pins and policy digest,
exact pack releases, selected YAML, analyzer and Python versions,
embedded Python bridge, CLI version, report schema and cache schema.
Bump the cache schema when changing adapter semantics or stored types.
Git scope and file counts are reconstructed every time. Identical
snapshots may share observations across scopes. Baselines are loaded and
compared anew. SARIF columns come from the current snapshot.

Each SQLite row has a SHA-256 checksum over the fixed-length key and
payload. Misses run the original dispatcher. Failed dispatches cannot
populate a row. Corrupt databases, checksum failures and lock contention
fall back to real analysis with stderr diagnostics. Storage failures
leave the fresh report intact. Unsafe paths fail configuration. The
database uses a SourceGuard application ID, a 75 ms busy timeout and a
16,384-page limit (64 MiB at 4 KiB per page). Keep the last four writes
of at most 8 MiB each. Updates and eviction share one transaction.
No additional analyzer workers are started.

## Reproduction

Use the [pinned environment](../README.md) from a trusted checkout, then
run `cargo build --release --locked` and `python tools/benchmark.py`.
The harness builds a disposable Git project with 64 copies per language
of the three metric fixtures, each expanded to eight functions. It adds
one newline to one file per language. The default policy runs the two
required analyzers. The harness checks exit status, scope size, byte
equality of canonical reports and cache diagnostics. It prints JSON
lines with raw wall times in milliseconds. No performance gate is set.

### Local observations on macOS 27.3.1 arm64

Rust 1.100.1, CPython 3.14.10, Lizard 1.26.2, ast-grep 0.51.4 and
Complexipy 9.0.0. Medians of five separate invocations except one
cold fill per scope. The pre-change run established the cost before
adding SQLite. Compare warm and fresh in the same final build.

| Scope | Files | Bytes | Before D4 | Fresh | Cold fill | Warm | Warm reduction |
|---|---:|---:|---:|---:|---:|---:|---:|
| Repository | 192 | 129027 | 466.70 | 401.69 | 401.36 | 173.06 | 57% |
| Changed | 3 | 2019 | 267.00 | 269.42 | 264.33 | 156.88 | 42% |

| Separate subprocess | Before full / changed (ms) | Final full / changed (ms) |
|---|---:|---:|
| Lizard CSV | 200.40 / 98.62 | 199.35 / 97.78 |
| ast-grep scan | 38.22 / 7.85 | 37.96 / 7.95 |
| Optional Complexipy bridge | 28.75 / 27.21 | 29.03 / 27.21 |

Standalone analyzer times include startup. The direct ast-grep probe
uses the checkout catalog including pytest. Complexipy runs separately
on Python inputs only. These probes cannot be added to reconstruct CLI
time. A minimal /usr/bin/true child took 2.58 ms initially and 2.43 ms
in the final run. Doctor took 104.99 and 93.33 ms respectively. Peak
child RSS across each harness run was 26,528 and 26,144 KiB using
getrusage(RUSAGE_CHILDREN), a high-water mark across commands. The
difference does not establish memory savings.

Version probes, Git selection, snapshot copying and hashing remain on
the warm path. The small cold versus fresh differences are within run
variation. These synthetic measurements do not predict hit rates in
active editing or latency on other machines.
