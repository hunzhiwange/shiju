//! Fixed Linux Kiro V3 entry for native sessions with a current full access grant.
use super::super::{LINUX_GNU, Stage, installed_runtime_exists, publish_linux_runtime, root};
use super::{Profile, Reviewed};
use crate::install::InstallLog;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Read,
    os::unix::fs::MetadataExt,
    path::Path,
};

const AGENT: &str = "kiro";
const MANIFEST: &str = include_str!("../../../../../../patches/acp-model-source/kiro/linux.json");

pub(super) const PROFILE: Profile = Profile::Reviewed(&Reviewed {
    supports_target: || manifest().is_ok_and(|manifest| manifest.target().is_ok()),
    discover,
    discover_host: None,
    install: |log| Box::pin(install(log)),
    verify_launch,
});

#[derive(Deserialize)]
struct Manifest {
    revision: String,
    bin: String,
    #[serde(rename = "managed_args")]
    native_args: Vec<String>,
    native_entry: String,
    node_entry: String,
    server_entry: String,
    server_sha256: String,
    launcher_sha256: String,
    targets: BTreeMap<String, Target>,
}

#[derive(Deserialize)]
struct Target {
    elf_machine: u16,
    native_sha256: String,
    node_sha256: String,
}

impl Manifest {
    fn target(&self) -> Result<&Target, String> {
        self.targets
            .get(std::env::consts::ARCH)
            .filter(|_| LINUX_GNU)
            .ok_or_else(|| "No fixed Kiro artifact for this Linux target".into())
    }
}

fn manifest() -> Result<Manifest, String> {
    serde_json::from_str(MANIFEST).map_err(|_| "Invalid Kiro Linux manifest".into())
}

fn verify_file(
    directory: &Path,
    name: &str,
    expected: &str,
    executable: bool,
    elf_machine: Option<u16>,
) -> Result<(), String> {
    let path = directory.join(name);
    let owner = unsafe { libc::geteuid() };
    for ancestor in path.ancestors().skip(1).take_while(|path| path.starts_with(directory)) {
        let metadata = ancestor.symlink_metadata().map_err(|_| "Missing Kiro runtime directory")?;
        if !metadata.is_dir() || metadata.uid() != owner || metadata.mode() & 0o7022 != 0 {
            return Err("Unsafe Kiro runtime directory".into());
        }
    }
    let metadata = path.symlink_metadata().map_err(|_| "Missing Kiro Linux artifact")?;
    if !metadata.is_file()
        || metadata.uid() != owner
        || metadata.nlink() != 1
        || metadata.mode() & 0o7022 != 0
        || (executable && metadata.mode() & 0o100 == 0)
    {
        return Err("Unsafe Kiro Linux artifact".into());
    }
    let mut file = File::open(path).map_err(|_| "Cannot read Kiro Linux artifact")?;
    let mut digest = Sha256::new();
    if let Some(machine) = elf_machine {
        let mut header = [0; 64];
        file.read_exact(&mut header).map_err(|_| "Missing Kiro ELF header")?;
        if &header[..7] != b"\x7fELF\x02\x01\x01"
            || !matches!(u16::from_le_bytes([header[16], header[17]]), 2 | 3)
            || u16::from_le_bytes([header[18], header[19]]) != machine
            || u32::from_le_bytes([header[20], header[21], header[22], header[23]]) != 1
            || u16::from_le_bytes([header[52], header[53]]) != 64
        {
            return Err("Kiro Linux artifact architecture mismatch".into());
        }
        digest.update(header);
    }
    let mut buffer = [0; 64 * 1024];
    loop {
        let count = file.read(&mut buffer).map_err(|_| "Cannot hash Kiro Linux artifact")?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    if hex::encode(digest.finalize()) != expected {
        return Err("Fixed Kiro Linux artifact checksum mismatch".into());
    }
    Ok(())
}

fn discover(root: &Path) -> Result<Option<(String, Vec<String>)>, String> {
    let manifest = manifest()?;
    let target = manifest.target()?;
    if !installed_runtime_exists(&root.join(&manifest.revision))? {
        return Ok(None);
    }
    let directory = root
        .canonicalize()
        .map_err(|_| "Cannot resolve Kiro installation root")?
        .join(&manifest.revision);
    for (name, digest, executable, machine) in [
        (&manifest.bin, &manifest.launcher_sha256, true, None),
        (&manifest.native_entry, &target.native_sha256, true, Some(target.elf_machine)),
        (&manifest.node_entry, &target.node_sha256, true, Some(target.elf_machine)),
        (&manifest.server_entry, &manifest.server_sha256, false, None),
    ] {
        verify_file(&directory, name, digest, executable, machine)?;
    }
    let entry = directory
        .join(&manifest.bin)
        .into_os_string()
        .into_string()
        .map_err(|_| "Invalid Kiro launcher path")?;
    Ok(Some((entry, manifest.native_args)))
}

fn verify_launch(root: &Path, command: &Path, args: &[String]) -> Result<(), String> {
    let owned = |path: &Path, root: &Path| {
        path.strip_prefix(root)
            .ok()
            .and_then(|relative| relative.iter().next())
            .and_then(|directory| directory.to_str())
            .is_some_and(|name| name.starts_with("kiro-") && name.contains("-model-source-"))
    };
    if !owned(command, root)
        && !root.canonicalize().is_ok_and(|root| {
            owned(command, &root) || command.canonicalize().is_ok_and(|path| owned(&path, &root))
        })
    {
        return Ok(());
    }
    let (entry, expected_args) = discover(root)?.ok_or("Missing fixed Kiro Linux installation")?;
    if args != expected_args.as_slice() || command != Path::new(&entry) {
        return Err("Unexpected fixed Kiro Linux entry or arguments".into());
    }
    Ok(())
}

async fn install(log: &mut InstallLog) -> Result<(), String> {
    let runtime = root(AGENT)?;
    if discover(&runtime)?.is_some() {
        return Ok(());
    }
    let manifest = manifest()?;
    let stage = Stage::new(AGENT, &runtime)?;
    let installer = stage.0.join("install_linux.py");
    for (name, contents) in [
        ("linux.json", MANIFEST),
        (
            "install_linux.py",
            include_str!("../../../../../../patches/acp-model-source/kiro/install_linux.py"),
        ),
        ("apply.py", include_str!("../../../../../../patches/acp-model-source/kiro/apply.py")),
        ("patch.json", include_str!("../../../../../../patches/acp-model-source/kiro/patch.json")),
        (
            "apply_linux.py",
            include_str!("../../../../../../patches/acp-model-source/kiro/apply_linux.py"),
        ),
        (
            "launcher_linux.py",
            include_str!("../../../../../../patches/acp-model-source/kiro/launcher_linux.py"),
        ),
    ] {
        fs::write(stage.0.join(name), contents).map_err(|_| "Cannot stage Kiro Linux installer")?;
    }
    crate::install::run_installer(
        log,
        "安装固定 Kiro Linux 制品",
        "python3",
        &[
            "-I",
            installer.to_str().ok_or("Invalid Kiro installer path")?,
            stage.0.to_str().ok_or("Invalid Kiro staging path")?,
        ],
    )
    .await?;
    discover(&stage.0)?.ok_or("Fixed Kiro Linux installation was not staged")?;
    publish_linux_runtime(&stage.0.join(&manifest.revision), &runtime.join(&manifest.revision))?;
    discover(&runtime)?.ok_or("Fixed Kiro Linux installation was not published")?;
    Ok(())
}

#[cfg(test)]
#[path = "kiro_tests.rs"]
mod tests;
