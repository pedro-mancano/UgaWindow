#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]

pub mod copilot;
pub mod core;
pub mod customizations;
pub mod runner;
#[cfg(feature = "egui-ui")]
pub mod ui;
pub mod workspace;
