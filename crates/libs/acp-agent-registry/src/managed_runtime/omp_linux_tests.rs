use super::verify_elf_header;

#[test]
fn acp_linux_omp_rejects_other_architectures_and_non_elf_entries() {
    let mut header = [0; 20];
    assert!(verify_elf_header(&header, 62).is_err());
    header[..7].copy_from_slice(b"\x7fELF\x02\x01\x01");
    for (machine, other_machine) in [(62u16, 183), (183, 62)] {
        header[18..20].copy_from_slice(&machine.to_le_bytes());
        assert!(verify_elf_header(&header, machine).is_ok());
        assert!(verify_elf_header(&header, other_machine).is_err());
    }
    header[5] = 2;
    assert!(verify_elf_header(&header, 183).is_err());
}

#[cfg(all(target_env = "gnu", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn acp_linux_omp_rejects_the_other_managed_revision_at_launch() {
    let other = if cfg!(target_arch = "x86_64") { "aarch64" } else { "x86_64" };
    let temporary = tempfile::tempdir().unwrap();
    let root = temporary.path();
    let command = root.join(format!("omp-18.22.0-linux-cli-{other}/omp"));
    let error = super::super::linux_cli::verify_launch("omp", root, &command, &["acp".into()])
        .unwrap_err();
    assert_eq!(error, "Fixed Linux ACP executable belongs to a different architecture");
}
