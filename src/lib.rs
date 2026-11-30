pub mod core;

#[cfg(feature = "client")]
pub use client::{
    error::ClientError,
    inputs::{InputSource, InputStore},
};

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
mod scaffold;
