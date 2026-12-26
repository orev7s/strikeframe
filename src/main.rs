#![forbid(unsafe_code)]

pub mod cli;
mod passes;
mod review;

fn main() -> std::process::ExitCode {
    cli::run()
}
