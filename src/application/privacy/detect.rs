use std::collections::HashSet;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use sha2::{Digest, Sha256};

use super::{PrivacyError, Rule};
use crate::InputStore;

const MIN_EMBEDDED_INPUT: usize = 32;
const MIN_SESSION_LEN: usize = 64;
const COOKIE_PREFIX: &[u8] = b"53616c7465645f5f";
type Fingerprint = [u8; 32];

pub(super) fn prohibited_path(path: &[u8]) -> bool {
    let path = path.to_ascii_lowercase();
    let mut components = path.split(|byte| *byte == b'/');
    let root = components.next().unwrap_or_default();
    let basename = components.next_back().unwrap_or(root);

    if path.split(|byte| *byte == b'/').any(|name| {
        name == b".aoc-toolkit"
            || name == b".env"
            || (name.starts_with(b".env.") && name != b".env.example")
    }) {
        return true;
    }

    if contains(&path, b"example") {
        return false;
    }

    matches!(
        basename,
        b"input.txt" | b"puzzle.md" | b"puzzle.html" | b"puzzle.txt"
    ) || basename.ends_with(b".input.txt")
        || (matches!(root, b"input" | b"inputs") && basename.ends_with(b".txt"))
}

#[derive(Default)]
pub(super) struct Detector {
    inputs: HashSet<Fingerprint>,
    embedded_inputs: Vec<Vec<u8>>,
    sessions: HashSet<Fingerprint>,
}

impl Detector {
    pub fn from_local_cache() -> Result<Self, PrivacyError> {
        let inputs = InputStore::global_cache_root().map_err(|_| PrivacyError::CacheLocation)?;
        let cache = inputs.parent().ok_or(PrivacyError::CacheLocation)?;
        let mut detector = Self::default();
        detector
            .collect_inputs(&inputs)
            .map_err(PrivacyError::CacheIo)?;
        detector
            .collect_sessions(&cache.join("sessions"))
            .map_err(PrivacyError::CacheIo)?;
        Ok(detector)
    }

    fn collect_inputs(&mut self, root: &Path) -> io::Result<()> {
        for account in entries(root)?.into_iter().flatten() {
            let account = account?;
            if !account.file_type()?.is_dir() || !decimal_name(account.file_name().to_str()) {
                continue;
            }
            for year in fs::read_dir(account.path())? {
                let year = year?;
                if !year.file_type()?.is_dir() || !decimal_name(year.file_name().to_str()) {
                    continue;
                }
                for day in fs::read_dir(year.path())? {
                    let day = day?;
                    let name = day.file_name();
                    let stem = name.to_str().and_then(|name| name.strip_suffix(".txt"));
                    if !day.file_type()?.is_file() || !decimal_name(stem) {
                        continue;
                    }
                    let data = normalize(&fs::read(day.path())?);
                    if !data.is_empty()
                        && self.inputs.insert(fingerprint(&data))
                        && data.len() >= MIN_EMBEDDED_INPUT
                    {
                        self.embedded_inputs.push(data);
                    }
                }
            }
        }
        Ok(())
    }

    fn collect_sessions(&mut self, root: &Path) -> io::Result<()> {
        for entry in entries(root)?.into_iter().flatten() {
            let entry = entry?;
            let name = entry.file_name();
            if let Some(stem) = name.to_str().and_then(|name| name.strip_suffix(".txt")) {
                let mut digest = Fingerprint::default();
                if hex::decode_to_slice(stem, &mut digest).is_ok() && entry.file_type()?.is_file() {
                    self.sessions.insert(digest);
                }
            }
        }
        Ok(())
    }

    pub fn input_count(&self) -> usize {
        self.inputs.len()
    }

    pub fn content_rules(&self, blob: &[u8]) -> Vec<Rule> {
        let decoded = decode_utf16_blob(blob);
        let decoded = decoded.as_deref().map(str::as_bytes);
        let mut rules = Vec::new();
        if self.matches_input(blob) || decoded.is_some_and(|text| self.matches_input(text)) {
            rules.push(Rule::CachedInput);
        }
        if self.matches_session(blob) || decoded.is_some_and(|text| self.matches_session(text)) {
            rules.push(Rule::SessionCredential);
        }
        if puzzle_prose(blob) || decoded.is_some_and(puzzle_prose) {
            rules.push(Rule::PuzzleProse);
        }
        rules
    }

    pub fn inspect_path<'a>(&self, path: &'a [u8]) -> (Vec<Rule>, &'a [u8]) {
        let mut rules = Vec::new();
        if self.matches_session(path) {
            rules.push(Rule::SessionCredential);
        }
        if path
            .split(|byte| *byte == b'/')
            .any(|part| self.matches_input(part))
        {
            rules.push(Rule::CachedInput);
        }
        let display_path = if rules.is_empty() {
            path
        } else {
            b"[redacted path]"
        };
        (rules, display_path)
    }

    fn matches_input(&self, blob: &[u8]) -> bool {
        if self.inputs.is_empty() {
            return false;
        }
        let blob = normalize(blob);
        // shortcut: naive substring search, use a multi-pattern matcher if large caches slow audits.
        self.inputs.contains(&fingerprint(&blob))
            || self
                .embedded_inputs
                .iter()
                .any(|input| contains(&blob, input))
    }

    fn matches_session(&self, blob: &[u8]) -> bool {
        let mut offset = 0;
        for run in blob.split(|byte| !byte.is_ascii_hexdigit()) {
            if run.len() >= MIN_SESSION_LEN
                && (run[..COOKIE_PREFIX.len()].eq_ignore_ascii_case(COOKIE_PREFIX)
                    || self.sessions.contains(&fingerprint(run))
                    || blob[..offset].ends_with(b"session=")
                    || blob[..offset].ends_with(b"SESSION_ID="))
            {
                return true;
            }
            offset += run.len() + 1;
        }
        false
    }
}

fn decode_utf16_blob(blob: &[u8]) -> Option<String> {
    let (decode, bytes): (fn([u8; 2]) -> u16, _) = match blob {
        [0xff, 0xfe, bytes @ ..] => (u16::from_le_bytes, bytes),
        [0xfe, 0xff, bytes @ ..] => (u16::from_be_bytes, bytes),
        _ => return None,
    };
    let units = bytes.as_chunks::<2>().0.iter().copied().map(decode);
    Some(
        char::decode_utf16(units)
            .map(|character| character.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
    )
}

fn entries(path: &Path) -> io::Result<Option<fs::ReadDir>> {
    match path.symlink_metadata() {
        Ok(metadata) if metadata.is_dir() => fs::read_dir(path).map(Some),
        Ok(_) => Ok(None),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn decimal_name(name: Option<&str>) -> bool {
    name.is_some_and(|name| !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_digit()))
}

fn fingerprint(bytes: &[u8]) -> Fingerprint {
    Sha256::digest(bytes).into()
}

fn normalize(data: &[u8]) -> Vec<u8> {
    let mut normalized = Vec::with_capacity(data.len());
    for line in data.split(|byte| *byte == b'\n') {
        let start = normalized.len();
        normalized.extend(line.iter().copied().filter(|byte| *byte != b'\r'));
        normalized.truncate(start + normalized[start..].trim_ascii_end().len());
        normalized.push(b'\n');
    }
    normalized.truncate(normalized.trim_ascii_end().len());
    normalized
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn puzzle_prose(blob: &[u8]) -> bool {
    if contains(blob, b"class=\"day-desc\"") {
        return true;
    }

    let mut day_heading = false;
    let mut part_heading = false;
    for line in blob.split(|byte| *byte == b'\n') {
        let line = line.trim_ascii();
        if let Some(title) = line.strip_prefix(b"--- Day ") {
            let digits = title
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            day_heading |= digits != 0 && title.get(digits) == Some(&b':');
        }
        part_heading |= line == b"--- Part Two ---";
        if day_heading && part_heading {
            return true;
        }
    }
    false
}
