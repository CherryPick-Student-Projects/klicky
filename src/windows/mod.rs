//! Native Windows input, audio, desktop and per-user application lifecycle.
pub mod audio;
mod bundle;
pub(crate) mod cli;
mod config;
pub mod control;
pub mod desktop;
mod files;
pub mod input;
mod lifecycle;
pub(crate) mod package;
mod paths;
pub mod pipe;
mod process;
pub mod protocol;
pub mod runtime;
mod service;
mod session;
mod startup;
pub mod transactions;

pub use config::ConfigStore;
pub use lifecycle::InstanceOwner;
pub use paths::Paths;
pub(crate) use paths::{local_app_data, profile_dir};
pub use process::ServerProcess;
