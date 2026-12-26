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
