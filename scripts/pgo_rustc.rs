use std::{env, process::Command};

fn main() {
    let mut args = env::args_os().skip(1);
    let mut rustc = Command::new(args.next().unwrap());
    let args: Vec<_> = args.collect();
    rustc.args(&args);

    // Keep profile flags away from host tools and cc-rs native dependencies
    if args.iter().any(|arg| arg == "--target")
        && args.iter().any(|arg| arg == "--crate-name")
        && args
            .iter()
            .any(|arg| arg.to_string_lossy().starts_with("--emit="))
    {
        rustc.args(env::var("PGO_RUSTFLAGS").unwrap().split('\x1f'));
    }

    std::process::exit(rustc.status().unwrap().code().unwrap_or(1));
}
