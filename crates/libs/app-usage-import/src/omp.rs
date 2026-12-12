use std::{
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

use serde_json::Value;

use super::pi::{self, Flavor, PiUsageMessage, PiUsageSnapshot};

const TITLE_SLOT_PROBE_BYTES: u64 = 4096;

pub fn opens_with_title_slot(path: &Path) -> io::Result<bool> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "Expected a session file"));
    }
    let mut line = Vec::new();
    BufReader::new(file.take(TITLE_SLOT_PROBE_BYTES)).read_until(b'\n', &mut line)?;
    if line.last() != Some(&b'\n') { return Ok(false); }
    Ok(serde_json::from_slice::<Value>(&line)
        .is_ok_and(|value| value["type"] == "title"))
}

pub fn shares_root_with_pi(omp_roots: &[PathBuf], pi_roots: &[PathBuf]) -> io::Result<bool> {
    fn canonical_roots(roots: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
        roots.iter().map(|root| match fs::canonicalize(root) {
            Ok(path) => Ok(path),
            Err(error) if error.kind() == io::ErrorKind::NotFound && root.is_absolute() => Ok(root.clone()),
            Err(error) => Err(error),
        }).collect()
    }
    let omp = canonical_roots(omp_roots)?;
    let pi = canonical_roots(pi_roots)?;
    Ok(omp.iter().any(|root| pi.contains(root)))
}

pub fn own_files(files: Vec<PathBuf>, shared_with_pi: bool) -> io::Result<Vec<PathBuf>> {
    select_files(files, shared_with_pi, true)
}

pub(crate) fn select_files(files: Vec<PathBuf>, shared: bool, omp: bool) -> io::Result<Vec<PathBuf>> {
    if !shared { return Ok(files); }
    let mut owned = Vec::new();
    for path in files {
        if opens_with_title_slot(&path)? == omp { owned.push(path); }
    }
    Ok(owned)
}

pub fn parse_file(path: &Path) -> io::Result<PiUsageSnapshot> {
    pi::parse_file_for(path, Flavor::Omp)
}

pub fn parse_reader(reader: impl BufRead) -> io::Result<(Vec<PiUsageMessage>, bool)> {
    pi::parse_reader_for(reader, Flavor::Omp)
}
