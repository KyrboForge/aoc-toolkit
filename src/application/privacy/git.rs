use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::str;

use super::PrivacyError;

pub(super) struct Git<'a> {
    directory: &'a Path,
}

pub(super) struct Entry<'a> {
    pub path: &'a [u8],
    pub blob: Option<&'a str>,
}

impl<'a> Git<'a> {
    pub fn discover(directory: &'a Path) -> Result<Self, PrivacyError> {
        let git = Self { directory };
        if !git
            .run(&["rev-parse", "--absolute-git-dir"])?
            .status
            .success()
        {
            return Err(PrivacyError::NotRepository);
        }
        Ok(git)
    }

    fn run(&self, args: &[&str]) -> Result<Output, PrivacyError> {
        Command::new("git")
            .current_dir(self.directory)
            .args(["--no-replace-objects", "-c", "core.fsmonitor=false"])
            .args(args)
            .env_remove("SESSION_ID")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(PrivacyError::GitIo)
    }

    fn read(&self, command: &'static str, args: &[&str]) -> Result<Vec<u8>, PrivacyError> {
        let output = self.run(args)?;
        if !output.status.success() {
            return Err(PrivacyError::Git(command));
        }
        Ok(output.stdout)
    }

    pub fn path(&self, args: &[&str]) -> Result<PathBuf, PrivacyError> {
        let mut command = vec!["rev-parse", "--path-format=absolute"];
        command.extend_from_slice(args);
        let bytes = self.read("rev-parse", &command)?;
        let bytes = bytes.strip_suffix(b"\n").ok_or(PrivacyError::GitData)?;
        #[cfg(windows)]
        let bytes = bytes.strip_suffix(b"\r").unwrap_or(bytes);
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStrExt;
            PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
        };
        #[cfg(not(unix))]
        let path = PathBuf::from(git_text(bytes)?);
        if !path.is_absolute() {
            return Err(PrivacyError::GitData);
        }
        Ok(path)
    }

    pub fn worktree(&self) -> Result<PathBuf, PrivacyError> {
        self.path(&["--show-toplevel"])
    }

    pub fn is_bare(&self) -> Result<bool, PrivacyError> {
        let output = self.read("rev-parse", &["rev-parse", "--is-bare-repository"])?;
        Ok(output == b"true\n")
    }

    pub fn blob(&self, oid: &str) -> Result<Vec<u8>, PrivacyError> {
        // shortcut: One Git process per distinct blob, use cat-file --batch if scans become slow.
        self.read("cat-file", &["cat-file", "blob", oid])
    }

    pub fn index(
        &self,
        mut scan: impl FnMut(Entry<'_>) -> Result<(), PrivacyError>,
    ) -> Result<(), PrivacyError> {
        let output = self.read(
            "ls-files",
            &["ls-files", "--stage", "--full-name", "-z", "--", ":/"],
        )?;
        for entry in nul_records(&output)? {
            let split = entry
                .iter()
                .position(|byte| *byte == b'\t')
                .ok_or(PrivacyError::GitData)?;
            let mut fields = git_text(&entry[..split])?.split_ascii_whitespace();
            let mode = fields.next().ok_or(PrivacyError::GitData)?;
            let oid = fields.next().ok_or(PrivacyError::GitData)?;
            scan(blob_entry(mode, oid, &entry[split + 1..])?)?;
        }
        Ok(())
    }

    pub fn staged(
        &self,
        scan: impl FnMut(Entry<'_>) -> Result<(), PrivacyError>,
    ) -> Result<(), PrivacyError> {
        // With no explicit base, Git compares against the empty tree on an unborn branch.
        self.diff("diff", &["--cached", "--ita-invisible-in-index"], scan)
    }

    pub fn outgoing(
        &self,
        remote: &str,
        updates: &[u8],
        mut scan: impl FnMut(Entry<'_>, Option<&str>) -> Result<(), PrivacyError>,
    ) -> Result<(), PrivacyError> {
        let mut tips = BTreeSet::new();
        let mut excluded = BTreeSet::new();
        for line in updates
            .split(|byte| *byte == b'\n')
            .filter(|line| !line.is_empty())
        {
            let fields: Vec<_> = line
                .split(u8::is_ascii_whitespace)
                .filter(|field| !field.is_empty())
                .collect();
            let [_, local, _, remote] = fields.as_slice() else {
                return Err(PrivacyError::PushInput);
            };
            let local = str::from_utf8(local).map_err(|_| PrivacyError::PushInput)?;
            let remote = str::from_utf8(remote).map_err(|_| PrivacyError::PushInput)?;
            if !is_oid(local) || !is_oid(remote) || local.len() != remote.len() {
                return Err(PrivacyError::PushInput);
            }
            if !is_zero_oid(local) {
                let commit = self
                    .revision(&format!("{local}^{{commit}}"))?
                    .ok_or(PrivacyError::OutgoingCommit)?;
                tips.insert(commit);
            }
            if !is_zero_oid(remote)
                && let Some(commit) = self.revision(&format!("{remote}^{{commit}}"))?
            {
                excluded.insert(commit);
            }
        }
        if tips.is_empty() {
            return Ok(());
        }

        // A push destination can be a URL or path. Only literal ref prefixes can name tracking refs.
        let remote_prefix = format!("refs/remotes/{remote}/HEAD");
        let remote_refs = format!("--remotes={remote}");
        let mut args = vec!["rev-list"];
        args.extend(tips.iter().map(String::as_str));
        args.push("--not");
        args.extend(excluded.iter().map(String::as_str));
        if self
            .run(&["check-ref-format", &remote_prefix])?
            .status
            .success()
        {
            args.push(&remote_refs);
        }
        args.push("--");

        let output = self.read("rev-list", &args)?;
        for oid in git_text(&output)?.lines() {
            if !is_oid(oid) {
                return Err(PrivacyError::GitData);
            }
            // Combined diffs include changes against all merge parents, including conflict resolutions.
            self.diff(
                "diff-tree",
                &["--root", "-c", "-r", "--no-commit-id", oid],
                |entry| scan(entry, Some(&oid[..7])),
            )?;
        }
        Ok(())
    }

    fn revision(&self, revision: &str) -> Result<Option<String>, PrivacyError> {
        let result = self.run(&[
            "rev-parse",
            "--verify",
            "--quiet",
            "--end-of-options",
            revision,
        ])?;
        match result.status.code() {
            Some(0) => {
                let oid = git_text(&result.stdout)?.trim_end();
                if !is_oid(oid) {
                    return Err(PrivacyError::GitData);
                }
                Ok(Some(oid.to_owned()))
            }
            Some(1) => Ok(None),
            _ => Err(PrivacyError::Git("rev-parse")),
        }
    }

    fn diff(
        &self,
        command: &'static str,
        options: &[&str],
        mut scan: impl FnMut(Entry<'_>) -> Result<(), PrivacyError>,
    ) -> Result<(), PrivacyError> {
        let mut args = vec![
            command,
            "--raw",
            "-z",
            "--no-abbrev",
            "--no-renames",
            "--no-color",
            "--no-relative",
            "--no-ext-diff",
            "--no-textconv",
            "--ignore-submodules=none",
        ];
        args.extend_from_slice(options);
        args.push("--");
        let output = self.read(command, &args)?;
        let mut records = nul_records(&output)?;
        while let Some(header) = records.next() {
            let path = records.next().ok_or(PrivacyError::GitData)?;
            // A combined diff has one source mode and OID per parent.
            let parents = header.iter().take_while(|byte| **byte == b':').count();
            if parents == 0 {
                return Err(PrivacyError::GitData);
            }
            let mut fields = git_text(&header[parents..])?.split_ascii_whitespace();
            let mode = fields.nth(parents).ok_or(PrivacyError::GitData)?;
            let oid = fields.nth(parents).ok_or(PrivacyError::GitData)?;
            let status = fields.next().ok_or(PrivacyError::GitData)?;
            if status.contains('U') {
                return Err(PrivacyError::UnmergedIndex);
            }
            if mode != "000000" {
                scan(blob_entry(mode, oid, path)?)?;
            }
        }
        Ok(())
    }
}

fn blob_entry<'a>(mode: &str, oid: &'a str, path: &'a [u8]) -> Result<Entry<'a>, PrivacyError> {
    if path.is_empty() || !is_oid(oid) {
        return Err(PrivacyError::GitData);
    }
    let blob = match mode {
        "100644" | "100755" | "120000" => Some(oid),
        "160000" => None,
        _ => return Err(PrivacyError::GitData),
    };
    Ok(Entry { path, blob })
}

fn is_oid(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_zero_oid(value: &str) -> bool {
    value.bytes().all(|byte| byte == b'0')
}

fn git_text(bytes: &[u8]) -> Result<&str, PrivacyError> {
    str::from_utf8(bytes).map_err(|_| PrivacyError::GitData)
}

fn nul_records(bytes: &[u8]) -> Result<impl Iterator<Item = &[u8]>, PrivacyError> {
    if !bytes.is_empty() && !bytes.ends_with(b"\0") {
        return Err(PrivacyError::GitData);
    }
    Ok(bytes
        .split_inclusive(|byte| *byte == 0)
        .map(|record| &record[..record.len() - 1]))
}
