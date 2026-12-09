use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use clap::Parser;
use goxlr_mini_daemon::{DaemonConfig, run_daemon};
use goxlr_mini_proto::{default_profile_path, default_socket_path};

#[derive(Parser, Debug)]
#[command(
    name = "goxlr-minid",
    about = "Pure-Rust GoXLR Mini (1220:8fe4) controller daemon"
)]
struct Args {
    #[arg(long, help = "Unix domain socket path for IPC clients")]
    socket: Option<PathBuf>,
    #[arg(long, help = "Declarative TOML profile path")]
    profile: Option<PathBuf>,
    #[arg(
        long,
        help = "Run against deterministic in-memory MockUsbTransport without hardware"
    )]
    mock: bool,
}

fn main() {
    let args = Args::parse();
    let cfg = DaemonConfig {
        socket_path: args.socket.unwrap_or_else(default_socket_path),
        profile_path: args.profile.unwrap_or_else(default_profile_path),
        mock: args.mock,
        mock_zero_pacing: false,
        poll_interval: Duration::from_millis(50),
    };

    let stop = Arc::new(AtomicBool::new(false));
    if let Err(err) = run_daemon(&cfg, stop, None) {
        eprintln!("goxlr-minid fatal error: {err}");
        std::process::exit(1);
    }
}
