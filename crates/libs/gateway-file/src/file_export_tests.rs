use super::*;
use std::fs;

#[test]
fn text_preserves_whitespace_and_save_as_preserves_binary_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_owned();
    let content = "  第一行\r\n第二行\n\n";
    fs::write(root.join("笔记 1.md"), content).unwrap();
    assert_eq!(
        export_file(root.clone(), "笔记 1.md", FileExportFormat::Text, None).unwrap(),
        content
    );
    let binary = [0, 1, 255, 13, 10];
    fs::write(root.join("blob.bin"), binary).unwrap();
    assert!(export_file(root.clone(), "blob.bin", FileExportFormat::Text, None).is_err());
    let encoded = export_file(root, "blob.bin", FileExportFormat::Base64, None).unwrap();
    assert_eq!(STANDARD.decode(encoded).unwrap(), binary);
}

#[test]
fn missing_files_directories_and_escapes_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("workspace");
    fs::create_dir(&root).unwrap();
    fs::write(dir.path().join("outside"), "data").unwrap();
    for path in ["missing.txt", ".", "../outside"] {
        assert!(export_file(root.clone(), path, FileExportFormat::AbsolutePath, None).is_err());
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path().join("outside"), root.join("link")).unwrap();
        assert!(export_file(root, "link", FileExportFormat::Base64, None).is_err());
    }
}

#[test]
fn github_link_uses_a_tracked_blob_and_encodes_each_component() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let repo = git2::Repository::init(root).unwrap();
    repo.remote("origin", "git@github.com:example/demo.git").unwrap();
    let path = Path::new("src/文件 #1.md");
    fs::create_dir(root.join("src")).unwrap();
    fs::write(root.join(path), "content").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(path).unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let author = git2::Signature::now("test", "test@example.com").unwrap();
    let id = repo.commit(Some("HEAD"), &author, &author, "initial", &tree, &[]).unwrap();
    assert_eq!(
        github_url(root, path, None).unwrap(),
        format!("https://github.com/example/demo/blob/{id}/src/%E6%96%87%E4%BB%B6%20%231.md")
    );
    assert!(github_url(root, Path::new("untracked"), None).is_none());
    let later = repo
        .commit(Some("HEAD"), &author, &author, "next", &tree, &[&repo.find_commit(id).unwrap()])
        .unwrap();
    let selected = github_url(root, path, Some(&id.to_string())).unwrap();
    assert!(selected.contains(&format!("/blob/{id}/")));
    assert!(!selected.contains(&later.to_string()));
    assert!(github_url(root, path, Some("HEAD~1")).is_none());
    repo.remote_set_url("origin", "https://github.com.invalid/example/demo.git").unwrap();
    assert!(github_url(root, path, None).is_none());
}
