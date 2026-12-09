//! Bounded extraction from a local video attachment using the configured FFmpeg executable.

use std::{path::Path, process::Stdio, time::Duration};

use tokio::{io::AsyncReadExt, process::Command};
use tokio_util::sync::CancellationToken;

use super::{Code, MediaFile, blocking};

const FRAME_LIMIT: usize = 6;
const FRAME_BYTES: usize = 4 * 1024 * 1024;
const AUDIO_BYTES: usize = 2 * 1024 * 1024;
const DEADLINE: Duration = Duration::from_secs(25);

pub(super) fn video_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.get(4..8) == Some(b"ftyp") {
        Some("video/mp4")
    } else if bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
        Some("video/webm")
    } else {
        None
    }
}

pub(super) async fn extract(
    executable: &Path,
    video: MediaFile,
    cancel: &CancellationToken,
) -> Result<(Vec<MediaFile>, Option<MediaFile>), Code> {
    let format = match (video.mime.as_str(), video_mime(&video.bytes)) {
        ("video/mp4" | "video/quicktime", Some("video/mp4")) => "mov",
        ("video/webm", Some("video/webm")) => "matroska",
        _ => return Err(Code::UnsupportedMedia),
    };
    let source = blocking(move || {
        use std::io::Write as _;
        let mut file = tempfile::NamedTempFile::new().map_err(|_| Code::Unavailable)?;
        file.write_all(&video.bytes).map_err(|_| Code::Unavailable)?;
        Ok(file)
    })
    .await?;
    let work = async {
        let frames = run(
            executable,
            source.path(),
            format,
            &[
                "-an",
                "-vf",
                "fps=1/5:start_time=0,scale=640:640:force_original_aspect_ratio=decrease",
                "-frames:v",
                "6",
                "-c:v",
                "mjpeg",
                "-f",
                "image2pipe",
            ],
            FRAME_BYTES,
            Some("30"),
        )
        .await?;
        let audio = match run(
            executable,
            source.path(),
            format,
            &["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", "-f", "wav"],
            AUDIO_BYTES,
            Some("30"),
        )
        .await
        {
            Ok(bytes)
                if bytes.len() >= 44 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WAVE" =>
            {
                // A WAV written to a pipe contains sentinel lengths.
                Some(MediaFile { mime: "audio/wav".into(), bytes: finalize_wav(bytes)? })
            }
            Err(Code::UnsupportedMedia) => None,
            Err(error) => return Err(error),
            Ok(_) => return Err(Code::UnsupportedMedia),
        };
        Ok((decode_frames(&frames)?, audio))
    };
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(Code::Conflict),
        result = tokio::time::timeout(DEADLINE, work) => result.unwrap_or(Err(Code::Unavailable)),
    }
}

pub(super) async fn extract_transcription_audio(
    executable: &Path,
    source: &Path,
) -> Result<MediaFile, Code> {
    // Cap the full recording and reject overflow rather than returning a partial transcript.
    const MAX_MP3_BYTES: usize = 2_410_000;
    let work = run(
        executable,
        source,
        "mov",
        &[
            "-map", "0:a:0", "-map_metadata", "-1", "-map_chapters", "-1", "-ac", "1", "-ar",
            "16000", "-c:a", "libmp3lame", "-b:a", "64k", "-f", "mp3",
        ],
        MAX_MP3_BYTES,
        None,
    );
    let bytes = tokio::time::timeout(DEADLINE, work).await.map_err(|_| Code::Unavailable)??;
    Ok(MediaFile { mime: "audio/mpeg".into(), bytes })
}

#[cfg(target_os = "macos")]
pub(super) async fn extract_macos_transcription_audio(
    source: &Path,
    extension: &str,
) -> Result<MediaFile, Code> {
    // Leave room for base64 encoding within the DashScope request limit.
    const MAX_FLAC_BYTES: u64 = 7_400_000;
    let work = async {
        let scratch = blocking(|| tempfile::tempdir().map_err(|_| Code::Unavailable)).await?;
        let scratch_path = tokio::fs::canonicalize(scratch.path()).await.map_err(|_| Code::Unavailable)?;
        let track = scratch_path.join("audio.m4a");
        let source = if extension.eq_ignore_ascii_case("m4a") {
            source
        } else {
            run_macos_audio_command(
                macos_audio_command("/usr/bin/avconvert", source, &scratch_path)?
                    .args(["--preset", "PresetAppleM4A", "--disableFastStart", "--source"])
                    .arg(source)
                    .arg("--output")
                    .arg(&track),
                &track,
                super::MAX_MEDIA_UPLOAD_BYTES as u64,
            )
            .await?;
            &track
        };
        let output = scratch_path.join("audio.flac");
        run_macos_audio_command(
            macos_audio_command("/usr/bin/afconvert", source, &scratch_path)?
                .args(["-f", "flac", "-d", "LEI16@16000", "-c", "1", "--mix"])
                .arg(source)
                .arg(&output),
            &output,
            MAX_FLAC_BYTES,
        )
        .await?;
        let bytes = super::attachment::read(&output).await?;
        Ok(MediaFile { mime: "audio/flac".into(), bytes })
    };
    tokio::time::timeout(DEADLINE, work).await.map_err(|_| Code::Unavailable)?
}

#[cfg(target_os = "macos")]
fn macos_audio_command(program: &str, source: &Path, scratch: &Path) -> Result<Command, Code> {
    // QuickTime containers can reference other files. Grant the converter read access to the
    // selected file, its own intermediate output, and the system resources needed to start.
    const PROFILE: &str = r#"
        (version 1)
        (allow default)
        (deny network*)
        (deny file-read-data)
        (allow file-read-data
            (literal "/")
            (literal (param "program"))
            (literal (param "source"))
            (subpath (param "scratch"))
            (subpath "/System/Library")
            (subpath "/System/Volumes/Preboot/Cryptexes/OS/System/Library/dyld")
            (subpath "/usr/lib")
            (subpath "/usr/share")
            (literal "/dev/null"))
        (deny file-write*)
        (allow file-write* (subpath (param "scratch")) (literal "/dev/null"))
    "#;
    let source = source.to_str().ok_or(Code::UnsupportedMedia)?;
    let scratch = scratch.to_str().ok_or(Code::Unavailable)?;
    let mut command = Command::new("/usr/bin/sandbox-exec");
    command
        .env_clear()
        .env("TMPDIR", scratch)
        .arg("-D")
        .arg(format!("program={program}"))
        .arg("-D")
        .arg(format!("source={source}"))
        .arg("-D")
        .arg(format!("scratch={scratch}"))
        .args(["-p", PROFILE, program]);
    Ok(command)
}

#[cfg(target_os = "macos")]
async fn run_macos_audio_command(
    command: &mut Command,
    output: &Path,
    max_bytes: u64,
) -> Result<(), Code> {
    use std::os::unix::process::ExitStatusExt as _;

    let limit = libc::rlimit { rlim_cur: max_bytes + 1, rlim_max: max_bytes + 1 };
    // Apply the file-size limit in the child before it opens the output file.
    unsafe {
        command.pre_exec(move || {
            if libc::setrlimit(libc::RLIMIT_FSIZE, &limit) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let status = command
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .map_err(|_| Code::Unavailable)?;
    let len = tokio::fs::metadata(output).await.map_or(0, |metadata| metadata.len());
    if status.signal() == Some(libc::SIGXFSZ) || len > max_bytes {
        return Err(Code::PayloadTooLarge);
    }
    if !status.success() || len == 0 {
        return Err(Code::UnsupportedMedia);
    }
    Ok(())
}

async fn run(
    executable: &Path,
    input: &Path,
    format: &str,
    options: &[&str],
    limit: usize,
    duration: Option<&str>,
) -> Result<Vec<u8>, Code> {
    let mut command = Command::new(executable);
    command
        .env_clear()
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .args([
            "-nostdin",
            "-hide_banner",
            "-loglevel",
            "error",
            "-threads",
            "1",
            "-filter_threads",
            "1",
            "-max_alloc",
            "67108864",
            "-protocol_whitelist",
            "file,pipe",
            "-f",
            format,
        ]);
    if format == "mov" {
        command.args(["-enable_drefs", "0"]);
    }
    command.arg("-i").arg(input);
    if let Some(duration) = duration {
        command.args(["-t", duration]);
    }
    let mut child = command
        .args(options)
        .arg("pipe:1")
        .spawn()
        .map_err(|_| Code::Unavailable)?;
    let mut output = Vec::new();
    child
        .stdout
        .take()
        .ok_or(Code::Unavailable)?
        .take((limit + 1) as u64)
        .read_to_end(&mut output)
        .await
        .map_err(|_| Code::Unavailable)?;
    if output.len() > limit {
        return Err(Code::PayloadTooLarge);
    }
    if !child.wait().await.map_err(|_| Code::Unavailable)?.success() || output.is_empty() {
        return Err(Code::UnsupportedMedia);
    }
    Ok(output)
}

fn decode_frames(mut bytes: &[u8]) -> Result<Vec<MediaFile>, Code> {
    let mut frames = Vec::new();
    while !bytes.is_empty() {
        if frames.len() == FRAME_LIMIT || !bytes.starts_with(&[0xff, 0xd8]) {
            return Err(Code::UnsupportedMedia);
        }
        let length =
            bytes.windows(2).position(|pair| pair == [0xff, 0xd9]).ok_or(Code::UnsupportedMedia)?
                + 2;
        let (frame, rest) = bytes.split_at(length);
        frames.push(MediaFile { mime: "image/jpeg".into(), bytes: frame.to_vec() });
        bytes = rest;
    }
    if frames.is_empty() {
        return Err(Code::UnsupportedMedia);
    }
    Ok(frames)
}

fn finalize_wav(mut bytes: Vec<u8>) -> Result<Vec<u8>, Code> {
    let mut offset = 12;
    while offset + 8 <= bytes.len() {
        let size_position = offset + 4;
        let data_position = offset + 8;
        if &bytes[offset..size_position] == b"data" {
            let data_size = (bytes.len() - data_position) as u32;
            if data_size == 0 {
                return Err(Code::UnsupportedMedia);
            }
            let riff_size = (bytes.len() - 8) as u32;
            bytes[4..8].copy_from_slice(&riff_size.to_le_bytes());
            bytes[size_position..data_position].copy_from_slice(&data_size.to_le_bytes());
            return Ok(bytes);
        }
        let size =
            u32::from_le_bytes(bytes[size_position..data_position].try_into().unwrap()) as usize;
        offset = data_position
            .checked_add(size)
            .and_then(|value| value.checked_add(size % 2))
            .ok_or(Code::UnsupportedMedia)?;
    }
    Err(Code::UnsupportedMedia)
}
