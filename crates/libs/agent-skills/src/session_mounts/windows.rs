use anyhow::{Result, ensure};
use std::{
    collections::HashMap,
    fs,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

pub(super) use config_runtime_paths::windows_private_dir::{
    DirectoryGuard, PrivateTempDir as ViewDirectory, validate_file_name,
};

const FILE_SHARE_READ: u32 = 0x0000_0001;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

pub(super) type DirectoryIdentity = Vec<(u32, u32, u32)>;

pub(super) fn directory_identity(path: &Path) -> Result<DirectoryIdentity> {
    Ok(DirectoryGuard::open(path)?.identity()?)
}

pub(super) fn private_directory() -> Result<ViewDirectory> {
    Ok(ViewDirectory::new_in(&std::env::temp_dir(), "shiju-session-skills-")?)
}

pub(super) fn verify_ordinary(metadata: &fs::Metadata) -> Result<()> {
    ensure!(
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0,
        "skill resources cannot contain Windows reparse points"
    );
    Ok(())
}

pub(super) fn open_read_only(path: &Path) -> Result<fs::File> {
    let file = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let metadata = file.metadata()?;
    verify_ordinary(&metadata)?;
    ensure!(metadata.is_file(), "invalid opened skill resource");
    Ok(file)
}

/// Copy into the private view and keep the copies open for shared read only.
pub(super) fn project(
    source: &Path,
    destination: &Path,
    files: &mut HashMap<PathBuf, fs::File>,
) -> Result<()> {
    let _source = DirectoryGuard::open(source)?;
    fs::create_dir(destination)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        validate_file_name(&name)?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        verify_ordinary(&metadata)?;
        let copy = destination.join(name);
        if metadata.is_dir() {
            project(&path, &copy, files)?;
        } else {
            let mut input = open_read_only(&path)?;
            let mut output = fs::OpenOptions::new().create_new(true).write(true).open(&copy)?;
            std::io::copy(&mut input, &mut output)?;
            drop(output);
            let file = open_read_only(&copy)?;
            files.insert(copy.canonicalize()?, file);
        }
    }
    Ok(())
}
