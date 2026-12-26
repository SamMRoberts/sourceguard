# SourceGuard 0.1.0

This archive contains the CLI, license notices and analyzer locks. Use a
trusted artifact for your platform. Check the published archive digest with
`shasum -a 256 -c SHA256SUMS` before extracting. Keep the extracted directory
in a trusted location. These commands start in that directory.

## Install prerequisites

Use Python 3.14.10 with venv and pip, Node 20+ with npm, and Git for Git
scopes. Select the native platform package for Linux x86_64 with glibc or
Apple silicon macOS. The CLI checks exact versions of Python, Lizard 1.26.2
and ast-grep 0.51.4. Installation requires access to the pinned packages.
Subsequent scans run offline. The lock includes the Complexipy 9.0.0
wheel for standard CPython 3.14 on the two supported platforms. Only
policies enabling CG001 require it at runtime.

```sh
set -e
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) platform=linux-x64-gnu ;;
  Darwin-arm64) platform=darwin-arm64 ;;
  *) echo "Unsupported platform" >&2; exit 1 ;;
esac
python3.14 -m venv venv
venv/bin/python -m pip install --require-hashes -r tools/requirements.txt
npm ci --prefix tools --ignore-scripts --no-audit --no-fund
export PATH="$PWD/bin:$PWD/venv/bin:$PWD/tools/node_modules/@ast-grep/cli-$platform:$PATH"
sourceguard --version
sourceguard doctor --config examples/sourceguard.yml
```

Keep these three absolute PATH entries in the same order in the shell or
CI job that runs SourceGuard. The ast-grep entry points directly to the
native binary. The Python entry must resolve to the virtual environment.
To avoid changing unrelated projects, scope PATH to the scanning shell.

In the project directory, use `sourceguard init` once if a policy is missing.
Then run `sourceguard doctor` and `sourceguard check`. The default policy
covers Rust, Python and TypeScript. Review [analyzer coverage](docs/analyzers.md)
and [exit codes](docs/cli-and-ci.md). Lizard cannot confirm per-file coverage
for files without functions. Structural matches are heuristics. SourceGuard
cannot establish semantic correctness or complete language coverage.

For agent use, run `sourceguard rules test` and follow the worked
example in `docs/coding-agents.md`. Merge `examples/downstream/AGENTS.md`
into the downstream repository instructions. The archive's root AGENTS.md is for SourceGuard development.
