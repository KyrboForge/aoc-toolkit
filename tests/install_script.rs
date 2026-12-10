#![cfg(unix)]

#[test]
fn shell_installer_offline_contract() {
    let output = std::process::Command::new("sh")
        .arg("tests/install.sh")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("run offline shell installer tests");
    assert!(
        output.status.success(),
        "installer test failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
