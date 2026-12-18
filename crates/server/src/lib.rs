// The editor's view types nest deeply; server rendering builds them
// without the type erasure of the browser's dev builds.
#![recursion_limit = "256"]
// loco's own `Result` carries a large error; every controller here returns it,
// as loco's handlers are written. The handlers are HTTP endpoints, not hot
// paths, so the size is loco's to own.
#![expect(clippy::result_large_err, reason = "loco's Result is large by design")]

pub mod animated_dyes;
pub mod api_error;
pub mod app;
pub mod client_ip;
pub mod controllers;
pub mod cookies;
pub mod data;
pub mod dtos;
pub mod frontend;
pub mod initializers;
pub mod limiter;
pub mod rpc;
pub mod services;
pub mod settings;
mod shared;
pub mod tasks;
