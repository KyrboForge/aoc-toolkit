pub mod registry;

mod package;
mod run;
mod scaffold;

pub use run::run;

pub(crate) use package::is_valid_package_name;
pub(crate) use run::{list_registered_days, plan, run_with_report};
pub(crate) use scaffold::{build_init_plan, build_new_plan};
