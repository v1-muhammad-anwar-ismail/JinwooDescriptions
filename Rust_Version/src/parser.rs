use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{anyhow, Context, Result};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct FfprobeFormat {
    #[serde(default)]
    pub duration: String,
    #[serde(default)]
    pub bit_rate: String,
    #[serde(default)]
    pub size: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct Tags {
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub title: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct Disposition {
    #[serde(default)]
    pub default: i32,
    #[serde(default)]
    pub forced: i32,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(dead_code)]
pub struct Stream {
    #[serde(default)]
    pub index: i32,
    #[serde(default)]
    pub codec_type: String,
    #[serde(default)]
    pub codec_name: String,
    #[serde(default)]
    pub width: i32,
    #[serde(default)]
    pub height: i32,
    #[serde(default)]
    pub bit_rate: String,
    #[serde(default)]
    pub tags: Tags,
    #[serde(default)]
    pub disposition: Disposition,
    #[serde(default)]
    pub channels: i32,
    #[serde(default)]
    pub sample_rate: String,
    #[serde(default)]
    pub bits_per_raw_sample: String,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FfprobeOutput {
    #[serde(default)]
    pub format: FfprobeFormat,
    #[serde(default)]
    pub streams: Vec<Stream>,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct MediaMetadata {
    pub raw_log: String,
    pub duration_sec: f64,
    pub video: Vec<Stream>,
    pub audio: Vec<Stream>,
    pub subtitle: Vec<Stream>,
}

/// Mencari file pendukung (binary seperti ffmpeg/ffprobe atau config seperti imgbb_key.txt)
/// di folder executable, working directory, folder saudara, atau `~/.config/jinwoodescription` (Linux).
pub fn find_bundled_file(file_name: &str) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(exe_path) = env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            candidates.push(exe_dir.join(file_name));
            for rel in ["..", "../..", "../../.."] {
                candidates.push(exe_dir.join(rel).join("Go_Version").join(file_name));
                candidates.push(exe_dir.join(rel).join("Rust_Version").join(file_name));
            }
        }
    }

    if let Ok(cwd) = env::current_dir() {
        candidates.push(cwd.join(file_name));
        for rel in ["..", "../.."] {
            candidates.push(cwd.join(rel).join("Go_Version").join(file_name));
            candidates.push(cwd.join(rel).join("Rust_Version").join(file_name));
        }
    }

    #[cfg(not(windows))]
    if let Some(home) = env::var_os("HOME") {
        candidates.push(
            PathBuf::from(home)
                .join(".config")
                .join("jinwoodescription")
                .join(file_name),
        );
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Mengembalikan path executable untuk tool eksternal lintas platform (`ffprobe.exe` di Windows, `ffprobe` / PATH di Linux).
pub fn resolve_tool_binary(base_or_exe_name: &str) -> PathBuf {
    let stem = base_or_exe_name
        .strip_suffix(".exe")
        .unwrap_or(base_or_exe_name);

    #[cfg(windows)]
    {
        let exe_name = format!("{stem}.exe");
        if let Some(found) = find_bundled_file(&exe_name) {
            return found;
        }
        PathBuf::from(exe_name)
    }

    #[cfg(not(windows))]
    {
        if let Some(found) = find_bundled_file(stem) {
            return found;
        }
        PathBuf::from(stem)
    }
}

/// Menjalankan `ffprobe` untuk membaca metadata video, audio, subtitle, dan durasi.
pub fn parse_media(file_path: &Path) -> Result<MediaMetadata> {
    let ffprobe_bin = resolve_tool_binary("ffprobe");
    let file_arg = file_path
        .to_str()
        .ok_or_else(|| anyhow!("path video mengandung karakter non-UTF8 yang tidak didukung"))?;

    let output = Command::new(&ffprobe_bin)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
            file_arg,
        ])
        .output()
        .with_context(|| {
            format!(
                "gagal menjalankan ffprobe ({}) — pastikan ffprobe.exe tersedia",
                ffprobe_bin.display()
            )
        })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(anyhow!(
            "ffprobe gagal dengan kode {:?}: {}",
            output.status.code(),
            stderr.trim()
        ));
    }

    let probe_data: FfprobeOutput = serde_json::from_slice(&output.stdout)
        .context("gagal parse output JSON dari ffprobe")?;

    let text_out = Command::new(&ffprobe_bin)
        .args(["-hide_banner", file_arg])
        .output()
        .ok();

    let raw_log = match text_out {
        Some(out) => {
            let err_s = String::from_utf8_lossy(&out.stderr);
            let out_s = String::from_utf8_lossy(&out.stdout);
            format!("{err_s}{out_s}")
        }
        None => String::new(),
    };

    let duration_sec = probe_data
        .format
        .duration
        .trim()
        .parse::<f64>()
        .unwrap_or(0.0);

    let mut meta = MediaMetadata {
        raw_log,
        duration_sec,
        video: Vec::new(),
        audio: Vec::new(),
        subtitle: Vec::new(),
    };

    for stream in probe_data.streams {
        match stream.codec_type.as_str() {
            "video" => meta.video.push(stream),
            "audio" => meta.audio.push(stream),
            "subtitle" => meta.subtitle.push(stream),
            _ => {}
        }
    }

    Ok(meta)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_deserialize_ffprobe_json_with_missing_optional_fields() {
        let raw = r#"{
            "format": { "duration": "1413.037", "size": "257394993" },
            "streams": [
                { "index": 0, "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080 },
                { "index": 1, "codec_type": "audio", "codec_name": "aac", "channels": 2, "disposition": { "default": 1 } },
                { "index": 2, "codec_type": "subtitle", "codec_name": "ass", "tags": { "language": "ind", "title": "Indonesian" } }
            ]
        }"#;
        let parsed: FfprobeOutput = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.format.duration, "1413.037");
        assert_eq!(parsed.streams.len(), 3);
        assert_eq!(parsed.streams[1].disposition.default, 1);
        assert_eq!(parsed.streams[2].tags.language, "ind");
    }

    #[test]
    fn test_real_ffprobe_and_bundled_tools_when_available() {
        let ffprobe = resolve_tool_binary("ffprobe");
        let ffmpeg = resolve_tool_binary("ffmpeg");
        let sample = Path::new("../Go_Version/File Hasil Encode Mp4/JinwooStream-KATOSS_S2-07-1080p-DubJP-SubID.mp4");
        let has_ffprobe = ffprobe.is_file()
            || Command::new(&ffprobe)
                .arg("-version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
        let has_ffmpeg = ffmpeg.is_file()
            || Command::new(&ffmpeg)
                .arg("-version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
        if sample.is_file() && has_ffprobe && has_ffmpeg {
            let meta = parse_media(sample).expect("ffprobe should parse sample mp4");
            assert!(meta.duration_sec > 1000.0);
            assert!(!meta.video.is_empty());
            assert!(!meta.audio.is_empty());
        }
    }
}
