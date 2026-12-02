//! Identity checks for the pinned Linux OMP standalone executable.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::File,
    io::Read,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
};

pub(super) const MANIFEST: &str =
    include_str!("../../../../../patches/acp-model-source/omp/linux.json");

#[derive(Deserialize)]
struct Manifest {
    targets: BTreeMap<String, Artifact>,
}

#[derive(Deserialize)]
struct Artifact {
    sha256: String,
    size: u64,
}

pub(super) fn verify(directory: &Path) -> Result<PathBuf, String> {
    let (target, machine) = match (cfg!(target_env = "gnu"), std::env::consts::ARCH) {
        (true, "x86_64") => ("x86_64-unknown-linux-gnu", 62),
        (true, "aarch64") => ("aarch64-unknown-linux-gnu", 183),
        _ => return Err("Unsupported managed OMP Linux architecture".into()),
    };
    let manifest: Manifest =
        serde_json::from_str(MANIFEST).map_err(|_| "Invalid reviewed OMP Linux manifest")?;
    let artifact = manifest.targets.get(target).ok_or("Missing reviewed OMP Linux target")?;
    let parent = directory.parent().ok_or("Missing managed OMP runtime parent")?;
    let name = directory.file_name().ok_or("Missing managed OMP runtime directory")?;
    let parent = parent.canonicalize().map_err(|_| "Missing managed OMP runtime parent")?;
    let entry = parent.join(name).join("omp");
    if entry.canonicalize().ok().as_deref() != Some(&entry) {
        return Err("Reviewed OMP Linux executable is missing or redirected".into());
    }
    let metadata = entry.symlink_metadata().map_err(|_| "Cannot stat OMP Linux executable")?;
    if !metadata.is_file()
        || metadata.permissions().mode() & 0o111 == 0
        || metadata.len() != artifact.size
    {
        return Err("Invalid reviewed OMP Linux executable metadata".into());
    }
    let mut file =
        File::open(&entry).map_err(|_| "Cannot open OMP Linux executable")?.take(artifact.size + 1);
    let mut header = [0; 20];
    file.read_exact(&mut header).map_err(|_| "Cannot read OMP Linux ELF header")?;
    verify_elf_header(&header, machine)?;
    let mut digest = Sha256::new();
    digest.update(header);
    let mut buffer = [0; 64 * 1024];
    let mut size = header.len() as u64;
    loop {
        let count = file.read(&mut buffer).map_err(|_| "Cannot hash OMP Linux executable")?;
        if count == 0 {
            break;
        }
        size += count as u64;
        digest.update(&buffer[..count]);
    }
    if size != artifact.size || hex::encode(digest.finalize()) != artifact.sha256 {
        return Err("Reviewed OMP Linux executable checksum mismatch".into());
    }
    Ok(entry)
}

fn verify_elf_header(header: &[u8; 20], machine: u16) -> Result<(), String> {
    // ELFCLASS64, ELFDATA2LSB and EV_CURRENT precede the target machine field.
    if header[..7] != *b"\x7fELF\x02\x01\x01"
        || u16::from_le_bytes([header[18], header[19]]) != machine
    {
        return Err("Invalid reviewed OMP Linux ELF architecture".into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "omp_linux_tests.rs"]
mod tests;
