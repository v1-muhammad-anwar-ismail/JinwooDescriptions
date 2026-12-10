use std::path::Path;

use anyhow::Result;

use crate::parser::MediaMetadata;

#[derive(Debug, Clone)]
pub struct UploadedShot {
    pub full_url: Option<String>,
    pub thumb_url: Option<String>,
}

/// Mengubah kode bahasa ISO-639-1 / ISO-639-2 menjadi nama bahasa lengkap.
pub fn get_full_language(code: &str) -> String {
    let lower = code.trim().to_lowercase();
    match lower.as_str() {
        "ind" | "id" => "Indonesian".to_string(),
        "eng" | "en" => "English".to_string(),
        "jpn" | "ja" => "Japanese".to_string(),
        "ara" | "ar" => "Arabic".to_string(),
        "chi" | "zh" | "zho" => "Chinese".to_string(),
        "hrv" | "hr" => "Croatian".to_string(),
        "cze" | "cs" | "ces" => "Czech".to_string(),
        "dan" | "da" => "Danish".to_string(),
        "dut" | "nl" | "nld" => "Dutch".to_string(),
        "fin" | "fi" => "Finnish".to_string(),
        "fre" | "fra" | "fr" => "French".to_string(),
        "fil" | "tl" => "Filipino".to_string(),
        "ger" | "deu" | "de" => "German".to_string(),
        "gre" | "ell" | "el" => "Greek".to_string(),
        "heb" | "he" => "Hebrew".to_string(),
        "hin" | "hi" => "Hindi".to_string(),
        "hun" | "hu" => "Hungarian".to_string(),
        "ita" | "it" => "Italian".to_string(),
        "kor" | "ko" => "Korean".to_string(),
        "may" | "ms" | "msa" => "Malay".to_string(),
        "nor" | "no" => "Norwegian".to_string(),
        "pol" | "pl" => "Polish".to_string(),
        "por" | "pt" => "Portuguese".to_string(),
        "rum" | "ron" | "ro" => "Romanian".to_string(),
        "rus" | "ru" => "Russian".to_string(),
        "spa" | "es" => "Spanish".to_string(),
        "swe" | "sv" => "Swedish".to_string(),
        "tha" | "th" => "Thai".to_string(),
        "tur" | "tr" => "Turkish".to_string(),
        "ukr" | "uk" => "Ukrainian".to_string(),
        "vie" | "vi" => "Vietnamese".to_string(),
        "" => "Unknown".to_string(),
        other => other.to_uppercase(),
    }
}

/// Menormalkan nama codec video dari ffprobe ke format deskripsi rilis.
pub fn normalize_video_codec(codec_name: &str) -> String {
    let lower = codec_name.trim().to_lowercase();
    match lower.as_str() {
        "hevc" | "h265" => "HEVC x265".to_string(),
        "h264" | "avc" => "H.264".to_string(),
        "av1" => "AV1".to_string(),
        "" => "Unknown".to_string(),
        other => other.to_uppercase(),
    }
}

/// Menentukan judul rilis akhir: memprioritaskan input pengguna, lalu auto-parse nama file.
pub fn resolve_release_title(file_path: &Path, custom_title: &str, meta: &MediaMetadata) -> String {
    let trimmed = custom_title.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }

    let base = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown");

    let dash_parts: Vec<&str> = base.split('-').collect();
    let parts: Vec<&str> = if dash_parts.len() >= 6 {
        dash_parts
    } else {
        base.split('_').collect()
    };

    if parts.len() >= 6 && parts[0] == "JinwooStream" {
        let anime_title = parts[1].replace('_', " ");
        let ep = parts[2];
        let res = parts[3];
        let codec_str = meta
            .video
            .first()
            .map(|v| normalize_video_codec(&v.codec_name))
            .unwrap_or_else(|| "Unknown".to_string());
        let dub = parts[4];
        let sub = parts[5..].join("-");

        return format!("[JinwooDescriptions] {anime_title} - {ep} [{res} {codec_str}][{dub}-{sub}]");
    }

    base.to_string()
}

/// Membangun string Markdown lengkap untuk deskripsi rilis anime.
pub fn build_markdown(
    file_path: &Path,
    custom_title: &str,
    _custom_url: &str,
    meta: &MediaMetadata,
    shots: &[UploadedShot],
) -> Result<String> {
    let title = resolve_release_title(file_path, custom_title, meta);

    let mut video_rows = String::new();
    for v in &meta.video {
        let bitrate = if v.bit_rate.trim().is_empty() {
            "VBR"
        } else {
            v.bit_rate.trim()
        };
        let codec_str = normalize_video_codec(&v.codec_name);
        video_rows.push_str(&format!(
            "| Unknown (WEB-DL) | {}x{} | {} | {} |\n",
            v.width, v.height, codec_str, bitrate
        ));
    }

    let mut audio_rows = String::new();
    for (idx, a) in meta.audio.iter().enumerate() {
        let lang = if a.tags.language.trim().is_empty() {
            "Unknown"
        } else {
            a.tags.language.trim()
        };
        let default_str = if a.disposition.default == 1 {
            "Yes"
        } else {
            "No"
        };
        let bitrate = if a.bit_rate.trim().is_empty() {
            "VBR"
        } else {
            a.bit_rate.trim()
        };
        audio_rows.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} |\n",
            idx + 1,
            get_full_language(lang),
            a.codec_name,
            a.channels,
            bitrate,
            default_str
        ));
    }

    let mut sub_rows = String::new();
    for (idx, s) in meta.subtitle.iter().enumerate() {
        let lang = if !s.tags.language.trim().is_empty() {
            s.tags.language.trim()
        } else if !s.tags.title.trim().is_empty() {
            s.tags.title.trim()
        } else {
            "Unknown"
        };
        let default_str = if s.disposition.default == 1 {
            "Yes"
        } else {
            "No"
        };
        let mut lang_name = get_full_language(lang);
        let title_tag = s.tags.title.trim();
        if !title_tag.is_empty() && !title_tag.eq_ignore_ascii_case(lang) {
            lang_name = format!("{lang_name} ({title_tag})");
        }
        sub_rows.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            idx + 1,
            lang_name,
            s.codec_name,
            default_str
        ));
    }

    // Pasangkan setiap screenshot yang memiliki URL full-res agar tidak pernah bergeser atau panic.
    let valid_pairs: Vec<(&str, &str)> = shots
        .iter()
        .filter_map(|shot| {
            let full = shot.full_url.as_deref().filter(|u| !u.is_empty())?;
            let thumb = shot
                .thumb_url
                .as_deref()
                .filter(|u| !u.is_empty())
                .unwrap_or(full);
            Some((thumb, full))
        })
        .collect();

    let mut screenshot_table = String::new();
    if !valid_pairs.is_empty() {
        screenshot_table.push_str("| | |\n| :---: | :---: |\n");
        for pair in valid_pairs.chunks(2) {
            let (t1, f1) = pair[0];
            let img1 = format!("[![Screenshot]({t1})]({f1})");
            let img2 = if pair.len() > 1 {
                let (t2, f2) = pair[1];
                format!("[![Screenshot]({t2})]({f2})")
            } else {
                String::new()
            };
            screenshot_table.push_str(&format!("| {img1} | {img2} |\n"));
        }
    }

    let md = format!(
        "# {title}\n\n\
        Silakan Unduh Episode pada icon unduh diatas!\n\n\
        ---\n\n\
        ### Encoding Info\n\
        * **Encoder:** JinwooStream\n\
        * **Concept:** Maximum visual quality at minimum file size.\n\n\
        #### Video\n\
        | Source | Resolution | Codec | Bitrate |\n\
        | :--- | :--- | :--- | :--- |\n\
        {video_rows}\n\
        #### Audio\n\
        | Track | Language | Codec | Channels | Bitrate | Default |\n\
        | :--- | :--- | :--- | :--- | :--- | :--- |\n\
        {audio_rows}\n\
        #### Subtitles (Softsub)\n\
        | Track | Language | Format | Default |\n\
        | :--- | :--- | :--- | :--- |\n\
        {sub_rows}\n\
        ---\n\n\
        ### Screenshots\n\
        *(Klik gambar untuk melihat resolusi penuh)*\n\n\
        {screenshot_table}"
    );

    Ok(md)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::{Disposition, Stream, Tags};

    fn sample_meta() -> MediaMetadata {
        MediaMetadata {
            raw_log: String::new(),
            duration_sec: 1420.0,
            video: vec![Stream {
                index: 0,
                codec_type: "video".to_string(),
                codec_name: "hevc".to_string(),
                width: 1920,
                height: 1080,
                bit_rate: String::new(),
                tags: Tags::default(),
                disposition: Disposition::default(),
                channels: 0,
                sample_rate: String::new(),
                bits_per_raw_sample: String::new(),
            }],
            audio: vec![Stream {
                index: 1,
                codec_type: "audio".to_string(),
                codec_name: "aac".to_string(),
                width: 0,
                height: 0,
                bit_rate: String::new(),
                tags: Tags {
                    language: "jpn".to_string(),
                    title: String::new(),
                },
                disposition: Disposition {
                    default: 1,
                    forced: 0,
                },
                channels: 2,
                sample_rate: "48000".to_string(),
                bits_per_raw_sample: String::new(),
            }],
            subtitle: vec![Stream {
                index: 2,
                codec_type: "subtitle".to_string(),
                codec_name: "ass".to_string(),
                width: 0,
                height: 0,
                bit_rate: String::new(),
                tags: Tags {
                    language: "ind".to_string(),
                    title: "Bahasa Indonesia".to_string(),
                },
                disposition: Disposition {
                    default: 1,
                    forced: 0,
                },
                channels: 0,
                sample_rate: String::new(),
                bits_per_raw_sample: String::new(),
            }],
        }
    }

    #[test]
    fn test_auto_title_jinwoostream_pattern() {
        let meta = sample_meta();
        let path = Path::new("JinwooStream-KATOSS_S2-07-1080p-DubJPEN-MultiSub.mkv");
        let title = resolve_release_title(path, "", &meta);
        assert_eq!(
            title,
            "[JinwooDescriptions] KATOSS S2 - 07 [1080p HEVC x265][DubJPEN-MultiSub]"
        );
    }

    #[test]
    fn test_build_markdown_handles_empty_screenshots_without_panic() {
        let meta = sample_meta();
        let path = Path::new("test.mp4");
        let md = build_markdown(path, "Custom Judul", "https://v1.jinwoostream.lol", &meta, &[])
            .expect("markdown generation should succeed");
        assert!(md.contains("# Custom Judul"));
        assert!(md.contains("| Unknown (WEB-DL) | 1920x1080 | HEVC x265 | VBR |"));
        assert!(md.contains("| 1 | Japanese | aac | 2 | VBR | Yes |"));
        assert!(md.contains("| 1 | Indonesian (Bahasa Indonesia) | ass | Yes |"));
    }

    #[test]
    fn test_build_markdown_screenshot_table_pairs() {
        let meta = sample_meta();
        let shots = vec![
            UploadedShot {
                full_url: Some("https://full/1.jpg".to_string()),
                thumb_url: Some("https://thumb/1.jpg".to_string()),
            },
            UploadedShot {
                full_url: Some("https://full/2.jpg".to_string()),
                thumb_url: None,
            },
            UploadedShot {
                full_url: Some("https://full/3.jpg".to_string()),
                thumb_url: Some("https://thumb/3.jpg".to_string()),
            },
        ];
        let md = build_markdown(Path::new("ep.mkv"), "Title", "", &meta, &shots).unwrap();
        assert!(md.contains("| [![Screenshot](https://thumb/1.jpg)](https://full/1.jpg) | [![Screenshot](https://full/2.jpg)](https://full/2.jpg) |"));
        assert!(md.contains("| [![Screenshot](https://thumb/3.jpg)](https://full/3.jpg) |  |"));
    }
}
