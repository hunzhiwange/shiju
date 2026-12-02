//! Windows executable lookup shared by discovery and process launch.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

fn executable_extensions(pathext: Option<&str>) -> impl Iterator<Item = String> + '_ {
    pathext
        .unwrap_or(".COM;.EXE;.BAT;.CMD")
        .split(';')
        .map(|extension| extension.trim().to_ascii_lowercase())
        .filter(|extension| matches!(extension.as_str(), ".exe" | ".com" | ".cmd" | ".bat"))
}

pub fn executable_candidate(path: &Path) -> bool {
    if !path.is_absolute()
        || path.ancestors().any(|ancestor| {
            ancestor.file_name().is_some_and(|name| name.eq_ignore_ascii_case("WindowsApps"))
                && ancestor
                    .parent()
                    .and_then(Path::file_name)
                    .is_some_and(|name| name.eq_ignore_ascii_case("Microsoft"))
        })
    {
        return false;
    }
    // App execution aliases are zero-length reparse points. Empty placeholder files
    // are also unusable. Check the link itself as well as its target.
    std::fs::symlink_metadata(path).is_ok_and(|metadata| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
            if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
                && !metadata.file_type().is_symlink()
            {
                return false;
            }
        }
        if metadata.file_type().is_symlink() {
            return std::fs::metadata(path)
                .is_ok_and(|target| target.is_file() && target.len() != 0);
        }
        metadata.is_file() && metadata.len() != 0
    })
}

/// Find an explicit extension or use PATHEXT in order within each PATH directory.
pub fn executable_candidates<'a>(
    program: &'a Path,
    directories: impl IntoIterator<Item = PathBuf> + 'a,
    pathext: Option<&str>,
) -> impl Iterator<Item = PathBuf> + 'a {
    let names = if program.extension().is_some() {
        vec![program.to_path_buf()]
    } else {
        executable_extensions(pathext)
            .map(|extension| {
                let mut name = OsString::from(program);
                name.push(extension);
                PathBuf::from(name)
            })
            .collect()
    };
    directories
        .into_iter()
        .filter(|dir| dir.is_absolute())
        .flat_map(move |directory| {
            names.iter().map(|name| directory.join(name)).collect::<Vec<_>>()
        })
        .filter_map(|path| {
            #[cfg(not(windows))]
            {
                // Keep discovery tests and host snapshots case-insensitive on POSIX.
                let name = path.file_name()?;
                let mut matches = std::fs::read_dir(path.parent()?)
                    .ok()?
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_name().eq_ignore_ascii_case(name))
                    .map(|entry| entry.path())
                    .collect::<Vec<_>>();
                matches.sort();
                matches.into_iter().find(|path| executable_candidate(path))
            }
            #[cfg(windows)]
            {
                executable_candidate(&path).then_some(path)
            }
        })
}
