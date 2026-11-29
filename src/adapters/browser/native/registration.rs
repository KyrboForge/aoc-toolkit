use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::adapters::browser::platform;

use super::is_native_origin;

const HOST_NAME: &str = "dev.kyrboforge.aoc_toolkit";

#[derive(Serialize)]
struct NativeHostManifest<'a> {
    name: &'static str,
    description: &'static str,
    path: &'a Path,

    #[serde(rename = "type")]
    transport: &'static str,

    allowed_origins: [String; 1],
}

pub(crate) fn install(extension_id: &str) -> io::Result<PathBuf> {
    let executable = std::env::current_exe()?.canonicalize()?;
    let directory = platform::native_hosts_dir()?;

    install_at(&directory, &executable, extension_id)
}

fn install_at(directory: &Path, executable: &Path, extension_id: &str) -> io::Result<PathBuf> {
    let origin = format!("chrome-extension://{extension_id}/");

    if !is_native_origin(&origin) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid browser extension ID",
        ));
    }

    if !executable.is_absolute() || !executable.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid native host executable",
        ));
    }

    let manifest = NativeHostManifest {
        name: HOST_NAME,
        description: "AOC Toolkit Native Messaging Host",
        path: executable,
        transport: "stdio",
        allowed_origins: [origin],
    };

    let content = serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?;

    fs::create_dir_all(directory)?;

    let destination = directory.join(format!("{HOST_NAME}.json"));

    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;

    temporary.write_all(&content)?;
    temporary.flush()?;

    temporary
        .persist_noclobber(&destination)
        .map_err(|error| error.error)?;

    Ok(destination)
}
