use super::super::super::windows_private_dir;
use super::write_private_config;
use std::path::PathBuf;

#[test]
fn windows_dimcode_private_provider_is_published_once_and_removed() {
    let local_app_data = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
    let launch = windows_private_dir::secure_new_temporary_directory(
        &local_app_data,
        "shiju-dimcode-test-",
    )
    .unwrap();
    let home = launch.path().join("v2");
    windows_private_dir::create_or_verify(&home).unwrap();

    let contents = br#"{"providers":[]}"#;
    write_private_config(&home, "providers.json", contents).unwrap();
    let provider = home.join("providers.json");
    windows_private_dir::verify_credential_file(&std::fs::File::open(&provider).unwrap()).unwrap();
    assert!(write_private_config(&home, "providers.json", b"replacement").is_err());
    assert_eq!(std::fs::read(&provider).unwrap().as_slice(), &contents[..]);

    drop(launch);
    assert!(!home.exists());
}
