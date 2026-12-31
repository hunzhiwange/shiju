use super::*;
use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir()
            .join(format!("app-session-content-{label}-{}-{id}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn read_jsonl_line_seeks_large_uncompressed_offset_precisely() {
    let dir = TempDir::new("seek-large");
    let path = dir.path().join("session.jsonl");
    let mut file = File::create(&path).expect("create jsonl");

    let first_line = r#"{"idx":0,"text":"first"}"#;
    writeln!(file, "{first_line}").expect("write first line");

    let filler = format!("{{\"pad\":\"{}\"}}\n", "a".repeat(4096));
    let mut offset = (first_line.len() + 1) as u64;
    for _ in 0..512 {
        file.write_all(filler.as_bytes()).expect("write filler");
        offset += filler.len() as u64;
    }
    assert!(offset > 2 * 1024 * 1024, "target offset should exceed 2 MiB");

    let target_line = r#"{"idx":513,"text":"target payload at large offset"}"#;
    file.write_all(target_line.as_bytes()).expect("write target line");
    file.write_all(b"\r\n").expect("write crlf");
    let tail_offset = offset + target_line.len() as u64 + 2;
    let tail_line = r#"{"idx":514,"text":"final without newline"}"#;
    file.write_all(tail_line.as_bytes()).expect("write tail line");
    drop(file);

    let got_first = read_jsonl_line(&path, 0, first_line.len() as u32).expect("read offset 0");
    assert_eq!(got_first, first_line.as_bytes());

    let got_target =
        read_jsonl_line(&path, offset, (target_line.len() + 2) as u32).expect("read large offset");
    assert_eq!(got_target, target_line.as_bytes());

    let got_target_no_newline =
        read_jsonl_line(&path, offset, target_line.len() as u32).expect("read exact body len");
    assert_eq!(got_target_no_newline, target_line.as_bytes());

    let got_tail =
        read_jsonl_line(&path, tail_offset, tail_line.len() as u32).expect("read eof line");
    assert_eq!(got_tail, tail_line.as_bytes());

    assert!(read_jsonl_line(&path, offset + 1, 10).is_err(), "mid-line offset must fail");
    assert!(read_jsonl_line(&path, tail_offset + 100, 10).is_err(), "offset past eof must fail");
    assert!(read_jsonl_line(&path, offset, 0).is_err(), "zero len must fail");
}

#[test]
fn read_jsonl_line_reads_compressed_zst_and_zstd_streams() {
    let dir = TempDir::new("compressed");
    let line0 = r#"{"line":0}"#;
    let line1 = r#"{"line":1,"value":"compressed target"}"#;
    let raw = format!("{line0}\n{line1}\n");
    let compressed = zstd::stream::encode_all(raw.as_bytes(), 1).expect("encode zstd");

    for name in ["rollout.jsonl.zst", "session.jsonl.zstd"] {
        let path = dir.path().join(name);
        std::fs::write(&path, &compressed).expect("write compressed file");

        let offset = (line0.len() + 1) as u64;
        let got = read_jsonl_line(&path, offset, line1.len() as u32).expect("read compressed line");
        assert_eq!(got, line1.as_bytes(), "failed for {name}");
    }
}
