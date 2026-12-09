//! Wayland-native GPUI controller (`goxlr-mini-ui`) for `goxlr-minid`.

mod model;
mod view;

use std::path::PathBuf;

use clap::Parser;
use goxlr_mini_proto::default_socket_path;

use crate::model::UiState;

#[derive(Parser, Debug)]
#[command(
    name = "goxlr-mini-ui",
    about = "Minimal Wayland GPUI interface for GoXLR Mini"
)]
struct Args {
    #[arg(long, help = "Override goxlr-minid Unix socket path")]
    socket: Option<PathBuf>,
}

fn main() {
    let args = Args::parse();
    let sock = args.socket.unwrap_or_else(default_socket_path);
    let state = UiState::new(sock);
    view::launch_app(state);
}
