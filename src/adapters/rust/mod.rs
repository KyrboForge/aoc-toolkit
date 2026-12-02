pub(super) mod benchmark;
pub mod registry;

mod package;
mod run;
mod scaffold;
mod testing;

pub(crate) use testing::test_day;

pub(crate) use benchmark::{benchmark, runtime_version};
pub use run::run;

pub(crate) use package::is_valid_package_name;
pub(crate) use run::{list_registered_days, plan, plan_cancellable, run_with_report};
pub(crate) use scaffold::{build_init_plan, build_new_plan};

#[cfg(feature = "tui")]
pub(crate) use run::registry_cancellable;
