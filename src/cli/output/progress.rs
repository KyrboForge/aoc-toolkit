use crate::application::progress::StarSnapshot;

pub(crate) fn print_snapshot(year: usize, source: &str, snapshot: &StarSnapshot) {
    println!(
        "{year}: {source} star snapshot (last synced at Unix timestamp {})",
        snapshot.synced_at_unix_seconds(),
    );
}

pub(crate) fn print_missing_snapshot(year: usize) {
    println!("{year}: No verified star snapshot available");
}
