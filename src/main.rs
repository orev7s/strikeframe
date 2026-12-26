#![forbid(unsafe_code)]

mod batch;
pub mod cli;
mod passes;
mod review;

fn main() -> std::process::ExitCode {
    cli::run()
}
