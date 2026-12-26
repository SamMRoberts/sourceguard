# sourceguard
A local Rust CLI and library for complexity and structural checks.
See the [roadmap](docs/roadmap.md) for delivery boundaries.

Build with stable Rust 1.100 or newer. Run `cargo build --locked`,
`cargo run --locked -- --help` and `cargo run --locked -- --version`.
Install locally with `cargo install --locked --path .`.
The [test strategy](docs/testing.md) and [agent guide](AGENTS.md)
describe the required checks.

Run `sourceguard init --root .` in a new project to create
[sourceguard.yml](sourceguard.yml) once. See [policy](docs/policy-and-findings.md)
for the v1 configuration. Use `--config PATH` for an explicit policy path.

## Install the analyzers before testing

Use Python 3.14.10, npm with Node 20+, and a trusted absolute PATH.
Run these commands in this trusted checkout. Keep those absolute paths
on PATH when scanning another project. Tools are never installed by scans.

```sh
python3.14 -m venv target/tools
target/tools/bin/python -m pip install --require-hashes -r tools/requirements.txt
cp tools/package*.json target/
npm ci --prefix target --ignore-scripts --no-audit --no-fund
platform=darwin-arm64 # use linux-x64-gnu on Linux x86_64 with glibc
export PATH="$PWD/target/tools/bin:$PWD/target/node_modules/@ast-grep/cli-$platform:$PATH"
cargo run --locked -- doctor
```

The [manifest](tools/versions.json) records exact versions. Only
the platform-specific executable is used, without npm lifecycle scripts.
