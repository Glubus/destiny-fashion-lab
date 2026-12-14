// The editor's view types nest deeply; server rendering builds them
// without the type erasure of the browser's dev builds.
#![recursion_limit = "256"]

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
pub mod tasks;
