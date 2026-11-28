pub mod core;

#[cfg(feature = "client")]
mod client;

#[cfg(feature = "runner")]
pub mod runner;

#[cfg(feature = "cli")]
pub mod project;

#[cfg(feature = "cli")]
pub mod application;

#[cfg(feature = "cli")]
pub mod adapters;

#[cfg(feature = "cli")]
pub mod cli;

#[cfg(feature = "cli")]
// Remove this expectation when the init command uses the scaffold module.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Scaffolding is not wired into init yet")
)]
mod scaffold;
