//! The integration tests of the hub, as one test program: each file in this folder is a module.
//!
//! One program instead of one per file: every program links the whole library with tokio, axum and
//! winit, and on Windows the link is the slow part of a test build (docs/BUILD-ZEITEN.md). One part
//! alone: `cargo test --test it <module>::`.
//!
//! `window_program.rs` and `releases_origin.rs` stay programs of their own: the CI runs them with
//! the profile `release-test` as well, and a release build of this program would cost more.

#[path = "../common/mod.rs"]
mod common;

mod autostart_route;
mod catalog;
mod ciwatch;
mod cli;
mod detect;
mod fake_app_path;
mod family_cli;
mod hub;
mod launch;
mod launch_route;
mod linkicon;
mod monitor_run;
mod program_icon;
mod runners;
mod security;
mod terminal_update;
mod update_route;
mod webserve;
