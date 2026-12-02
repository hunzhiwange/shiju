use std::{
    fs::{self, DirBuilder, OpenOptions},
    io::{self, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
};

pub(super) fn prepare(home: &Path, workspace: &Path) -> io::Result<()> {
    let source = std::env::var_os("ACP_NOVA_TEST_CONSENT")
        .ok_or_else(|| io::Error::other("authorized Nova test consent is missing"))?;
    let consent = fs::read(source).map_err(|error| error.kind())?;
    let state = home.join(".nova");
    DirBuilder::new().mode(0o700).create(&state)?;
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(state.join("consent.json"))?
        .write_all(&consent)?;
    fs::write(workspace.join("nova-bound-probe.txt"), "NOVA_BOUND_FILE\n")
}
