use std::path::Path;

use crate::adapters::browser::RegistrationStatus;

pub(crate) fn print_install_report(path: &Path) {
    println!("✓ Native messaging host registered.");
    println!("Manifest: {}", path.display());
}

pub(crate) fn print_registration_status(status: &RegistrationStatus) {
    match status {
        RegistrationStatus::Missing => {
            println!("Native messaging host is not registered.");
        }

        RegistrationStatus::Registered => {
            println!("✓ Native messaging host is registered.");
        }

        RegistrationStatus::Stale => {
            println!("✗ Native messaging registration is stale.");
        }
    }
}

pub(crate) fn print_uninstall_report(removed: bool) {
    if removed {
        println!("✓ Native messaging host unregistered.");
    } else {
        println!("Native messaging host is not registered.");
    }
}
