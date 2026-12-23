//! MediaServo Server library.
//!
//! Re-exports all server modules for binary and integration test use.

// Lets modules compiled into both the library and the binary crate (lifecycle)
// use one canonical `mediaservo_server::...` path.
extern crate self as mediaservo_server;

pub mod accounts;
pub mod admin;
pub mod admin_cli;
pub mod apikeys;
pub mod audit;
pub mod auth_api;
pub mod break_glass;
pub mod config;
pub mod config_loader;
pub mod demand;
pub mod devices;
pub mod enrollment;
pub mod evidence;
pub mod floor;
pub mod health;
pub mod http_security;
pub mod instance_lock;
pub mod lifecycle;
pub mod monitor;
pub mod oidc;
pub mod on_demand;
pub mod relay;
pub mod roles;
pub mod rate_limit;
pub mod room;
pub mod secure_fs;
pub mod session;
pub mod room_config;
pub mod rooms;
pub mod sfu;
pub mod signaling;
pub mod static_files;
pub mod status;
pub mod tls;
pub mod turn;
pub mod watchdog;

// Re-export key dependencies for integration tests
pub use axum;
pub use tokio;

pub mod diag_sampling;

pub mod app_logs;

pub mod diag_safety;

pub mod cred;

pub mod capture_window;

pub mod diag_ticket;

pub mod diagnostics;
