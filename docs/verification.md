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
