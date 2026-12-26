use clap::Parser;
use sourceguard::cli::Cli;

fn main() -> std::process::ExitCode {
    Cli::parse().run()
}
