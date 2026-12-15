//! Native shell proof of concept: winit window + wgpu renderer showing a
//! full Destiny armor set (five slots) dyed by a shader, decoded by the
//! workspace's `tgx` and `viewer` crates.
//!
//! Usage:
//!   cargo run -p native-poc -- [--class titan|hunter|warlock] [--shader HASH] [--origin URL]
//!   cargo run -p native-poc -- --snapshot out.png [--width N] [--height N]
//!
//! Window controls: drag to orbit, wheel to zoom, R reset, Space toggles
//! auto-rotation, Esc quits.

mod gpu;
mod item;
mod math;
mod shell;

use std::error::Error;
use std::process::ExitCode;

struct Args {
    class: String,
    shader: u32,
    origin: String,
    snapshot: Option<(String, u32, u32)>,
}

fn parse_args() -> Args {
    let mut class = item::DEFAULT_CLASS.to_owned();
    let mut shader = item::DEFAULT_SHADER;
    let mut origin = item::ORIGIN.to_owned();
    let mut snapshot = None;
    let mut width = 900u32;
    let mut height = 1100u32;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--class" => {
                if let Some(value) = args.next() {
                    class = value;
                }
            }
            "--shader" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    shader = value;
                }
            }
            "--origin" => {
                if let Some(value) = args.next() {
                    origin = value;
                }
            }
            "--snapshot" => {
                if let Some(value) = args.next() {
                    snapshot = Some(value);
                }
            }
            "--width" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    width = value;
                }
            }
            "--height" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    height = value;
                }
            }
            other => eprintln!("ignored argument: {other}"),
        }
    }
    Args {
        class,
        shader,
        origin,
        snapshot: snapshot.map(|path| (path, width, height)),
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = parse_args();
    let scene = item::load(&args.class, args.shader, &args.origin)?;
    match args.snapshot {
        Some((path, width, height)) => {
            let camera = math::Camera::framing(scene.min, scene.max);
            gpu::snapshot(&scene, &camera, width, height, &path)
        }
        None => shell::run(scene),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
