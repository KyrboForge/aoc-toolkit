use crate::application::init::InitReport;

pub(crate) fn print_init_report(report: &InitReport) {
    println!("✓ Initialized project {}", report.package_name);
    println!("  Location: {}", report.root.display());
    println!();
    println!("Created files:");

    for file in &report.created_files {
        let relative = file.strip_prefix(&report.root).unwrap_or(file);

        println!("  + {}", relative.display());
    }
}
