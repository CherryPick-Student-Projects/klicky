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

#[cfg(test)]
struct TestRoot(std::path::PathBuf);
#[cfg(test)]
impl TestRoot {
    fn new() -> Self {
        let nonce = u128::from_le_bytes(process::current_identity().unwrap().nonce);
        let root = std::env::temp_dir().join(format!("klicky-{nonce:x}"));
        std::fs::create_dir(&root).unwrap();
        // Match Paths::discover even when TEMP contains a short path alias.
        Self(root.canonicalize().unwrap())
    }
    fn paths(&self) -> Paths {
        Paths::isolated(self.0.clone())
    }
}
#[cfg(test)]
impl Drop for TestRoot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
