use std::path::Path;

use anyhow::Result;

use crate::parser::MediaMetadata;

#[derive(Debug, Clone)]
pub struct UploadedShot {
    pub full_url: Option<String>,
    pub thumb_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoIdentity {
    pub series_key: String,
    pub season: u32,
    pub episode_num: Option<u32>,
    pub episode_label: Option<String>,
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

fn split_meta_tokens(raw: &str) -> Vec<String> {
    raw.split(['_', '-', ' ', '[', ']', '(', ')'])
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(ToString::to_string)
        .collect()
}

/// Memeriksa apakah token menyatakan season (mis. `S2`, `S02`, `S3`), dan mengembalikan nomornya.
fn parse_season_token(token: &str) -> Option<u32> {
    let upper = token.trim().to_ascii_uppercase();
    if let Some(rest) = upper.strip_prefix('S') {
        if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(n) = rest.parse::<u32>() {
                if n >= 1 && n < 100 {
                    return Some(n);
                }
            }
        }
        // Tangani format gabungan S02E05
        if let Some(e_pos) = rest.find('E') {
            let s_part = &rest[..e_pos];
            let e_part = &rest[e_pos + 1..];
            if !s_part.is_empty()
                && s_part.chars().all(|c| c.is_ascii_digit())
                && !e_part.is_empty()
                && e_part.chars().all(|c| c.is_ascii_digit())
            {
                if let Ok(n) = s_part.parse::<u32>() {
                    if n >= 1 && n < 100 {
                        return Some(n);
                    }
                }
            }
        }
    }
    None
}

fn detect_season_from_tokens(tokens: &[String]) -> Option<u32> {
    for (idx, tok) in tokens.iter().enumerate() {
        if let Some(s) = parse_season_token(tok) {
            return Some(s);
        }
        if tok.eq_ignore_ascii_case("season") {
            if let Some(next) = tokens.get(idx + 1) {
                if next.chars().all(|c| c.is_ascii_digit()) {
                    if let Ok(n) = next.parse::<u32>() {
                        if n >= 1 && n < 100 {
                            return Some(n);
                        }
                    }
                }
            }
        }
    }
    None
}

fn is_metadata_token(tok: &str) -> bool {
    let lower = tok.to_ascii_lowercase();
    if parse_season_token(tok).is_some() {
        return true;
    }
    if matches!(
        lower.as_str(),
        "jinwoostream"
            | "season"
            | "mkv"
            | "mp4"
            | "x265"
            | "x264"
            | "hevc"
            | "avc"
            | "av1"
            | "h265"
            | "h264"
            | "10bit"
            | "8bit"
            | "multisub"
            | "multidub"
            | "web-dl"
            | "webrip"
            | "bdrip"
            | "bluray"
    ) {
        return true;
    }
    if lower.starts_with("dub") || lower.starts_with("sub") {
        return true;
    }
    if lower.ends_with('p') && lower[..lower.len() - 1].chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    if lower == "4k" || lower == "2160p" {
        return true;
    }
    false
}

fn parse_episode_from_token(tok: &str) -> Option<(Option<u32>, Option<String>)> {
    let upper = tok.trim().to_ascii_uppercase();

    // Format S02E05
    if let Some(rest) = upper.strip_prefix('S') {
        if let Some(e_pos) = rest.find('E') {
            let s_part = &rest[..e_pos];
            let e_part = &rest[e_pos + 1..];
            if !s_part.is_empty()
                && s_part.chars().all(|c| c.is_ascii_digit())
                && !e_part.is_empty()
                && e_part.chars().all(|c| c.is_ascii_digit())
            {
                if let Ok(ep) = e_part.parse::<u32>() {
                    return Some((Some(ep), Some(ep.to_string())));
                }
            }
        }
    }

    // Format E01 / EP01
    for prefix in ["EP", "E"] {
        if let Some(rest) = upper.strip_prefix(prefix) {
            if !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()) {
                if let Ok(ep) = rest.parse::<u32>() {
                    return Some((Some(ep), Some(ep.to_string())));
                }
            }
        }
    }

    // Format angka murni: "01", "12", "24"
    if !upper.is_empty() && upper.len() <= 4 && upper.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(ep) = upper.parse::<u32>() {
            // Hindari salah deteksi tahun rilis seperti 2025/2026 sebagai nomor episode
            if ep < 1900 {
                return Some((Some(ep), Some(ep.to_string())));
            }
        }
    }

    // Format versi revisi seperti "01v2"
    if let Some(v_pos) = upper.find('V') {
        let num_part = &upper[..v_pos];
        let ver_part = &upper[v_pos + 1..];
        if !num_part.is_empty()
            && num_part.chars().all(|c| c.is_ascii_digit())
            && !ver_part.is_empty()
            && ver_part.chars().all(|c| c.is_ascii_digit())
        {
            if let Ok(ep) = num_part.parse::<u32>() {
                return Some((Some(ep), Some(ep.to_string())));
            }
        }
    }

    None
}

/// Mendeteksi kode seri, nomor Season, dan nomor Episode dari nama file video serta folder induknya.
/// - Tidak ada token `S2`, `S3`, dst. => Season 1.
/// - Ada token `S2`, `S3`, dst. => Season 2, Season 3, dst.
/// - Nomor episode dideteksi dari nama file video (mis. `_01_` => `1`).
pub fn detect_video_identity(file_path: &Path) -> VideoIdentity {
    let file_stem = file_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown");
    let parent_name = file_path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let file_tokens = split_meta_tokens(file_stem);
    let parent_tokens = split_meta_tokens(parent_name);

    let season = detect_season_from_tokens(&file_tokens)
        .or_else(|| detect_season_from_tokens(&parent_tokens))
        .unwrap_or(1);

    // Cari nomor episode dari nama file sebelum token resolusi/dub/sub.
    // Jika ada lebih dari satu angka di judul (mis. "MOB_PSYCHO_100_01_1080p"),
    // angka episode biasanya merupakan angka terakhir sebelum resolusi/codec/dub.
    let mut episode_num = None;
    let mut episode_label = None;

    for tok in &file_tokens {
        let lower = tok.to_ascii_lowercase();
        if lower.ends_with('p') && lower[..lower.len() - 1].chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        if lower.starts_with("dub") || lower.starts_with("sub") {
            break;
        }
        if parse_season_token(tok).is_some() && !tok.to_ascii_uppercase().contains('E') {
            continue;
        }
        if is_metadata_token(tok) && parse_episode_from_token(tok).is_none() {
            continue;
        }
        if let Some((num, lbl)) = parse_episode_from_token(tok) {
            episode_num = num;
            episode_label = lbl;
        }
    }

    // Ekstrak kunci seri (series_key) agar Season 1 dan Season 2 dikelompokkan dalam 1 judul seri
    let mut series_tokens: Vec<String> = Vec::new();
    let source_tokens = if !file_tokens.is_empty() {
        &file_tokens
    } else {
        &parent_tokens
    };

    for tok in source_tokens {
        if tok.eq_ignore_ascii_case("jinwoostream") {
            continue;
        }
        if is_metadata_token(tok) || parse_episode_from_token(tok).is_some() {
            if !series_tokens.is_empty() {
                break;
            }
            continue;
        }
        series_tokens.push(tok.to_ascii_uppercase());
    }

    let series_key = if series_tokens.is_empty() {
        file_stem.to_string()
    } else {
        series_tokens.join(" ")
    };

    VideoIdentity {
        series_key,
        season,
        episode_num,
        episode_label,
    }
}

/// Membentuk judul final episode sesuai aturan:
/// - Season 1 + custom title "Seikon no Qwaser" + Ep 1 => "Seikon no Qwaser Episode 1"
/// - Season 2 + custom title "Seikon no Qwaser" + Ep 1 => "Seikon no Qwaser Season 2 Episode 1"
pub fn format_episode_title(
    file_path: &Path,
    custom_series_title: &str,
    meta: &MediaMetadata,
    identity: &VideoIdentity,
) -> String {
    let trimmed = custom_series_title.trim();
    if !trimmed.is_empty() {
        let season_part = if identity.season > 1 {
            format!(" Season {}", identity.season)
        } else {
            String::new()
        };

        let ep_part = if let Some(ep) = identity.episode_num {
            format!(" Episode {ep}")
        } else if let Some(lbl) = &identity.episode_label {
            format!(" Episode {lbl}")
        } else {
            String::new()
        };

        return format!("{trimmed}{season_part}{ep_part}");
    }

    resolve_auto_title(file_path, meta, identity)
}

/// Fallback penamaan otomatis jika pengguna mengosongkan input judul.
pub fn resolve_auto_title(
    file_path: &Path,
    meta: &MediaMetadata,
    identity: &VideoIdentity,
) -> String {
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

    if parts.len() >= 6 && parts[0].eq_ignore_ascii_case("JinwooStream") {
        let season_part = if identity.season > 1 {
            format!(" Season {}", identity.season)
        } else {
            String::new()
        };
        let ep_part = if let Some(ep) = identity.episode_num {
            format!(" Episode {ep}")
        } else {
            String::new()
        };
        let codec_str = meta
            .video
            .first()
            .map(|v| normalize_video_codec(&v.codec_name))
            .unwrap_or_else(|| "Unknown".to_string());

        return format!(
            "{}{}{} [{}]",
            identity.series_key, season_part, ep_part, codec_str
        );
    }

    base.to_string()
}

/// Membersihkan karakter ilegal dari judul agar aman dijadikan nama file di Windows dan Linux.
pub fn sanitize_filename(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => ' ',
            other => other,
        })
        .collect();

    let collapsed = replaced
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let trimmed = collapsed.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        "JinwooDescription".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Membangun string Markdown lengkap untuk deskripsi rilis anime.
pub fn build_markdown(
    title: &str,
    meta: &MediaMetadata,
    shots: &[UploadedShot],
) -> Result<String> {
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
    fn test_season_and_episode_detection_for_qwaser_folders() {
        let meta = sample_meta();

        let p1 = Path::new(
            "D:/Anime/JinwooStream_QWASER_01-06_1080p_DubJP_SubIDEN_Mkv/JinwooStream_QWASER_01_1080p_DubJP_SubIDEN.mkv",
        );
        let id1 = detect_video_identity(p1);
        assert_eq!(id1.series_key, "QWASER");
        assert_eq!(id1.season, 1);
        assert_eq!(id1.episode_num, Some(1));
        assert_eq!(
            format_episode_title(p1, "Seikon no Qwaser", &meta, &id1),
            "Seikon no Qwaser Episode 1"
        );

        let p2 = Path::new(
            "D:/Anime/JinwooStream_QWASER_S2_01-06_1080p_DubJP_SubIDEN_Mkv/JinwooStream_QWASER_S2_01_1080p_DubJP_SubIDEN.mkv",
        );
        let id2 = detect_video_identity(p2);
        assert_eq!(id2.series_key, "QWASER");
        assert_eq!(id2.season, 2);
        assert_eq!(id2.episode_num, Some(1));
        assert_eq!(
            format_episode_title(p2, "Seikon no Qwaser", &meta, &id2),
            "Seikon no Qwaser Season 2 Episode 1"
        );

        // Kasus ketika file di dalam folder S2 tidak mencantumkan S2 di nama file-nya
        let p3 = Path::new(
            "D:/Anime/JinwooStream_QWASER_S2_07-12_1080p_DubJP_SubIDEN_Mkv/JinwooStream_QWASER_09_1080p_DubJP_SubIDEN.mkv",
        );
        let id3 = detect_video_identity(p3);
        assert_eq!(id3.series_key, "QWASER");
        assert_eq!(id3.season, 2);
        assert_eq!(id3.episode_num, Some(9));
        assert_eq!(
            format_episode_title(p3, "Seikon no Qwaser", &meta, &id3),
            "Seikon no Qwaser Season 2 Episode 9"
        );
    }

    #[test]
    fn test_sanitize_filename() {
        assert_eq!(
            sanitize_filename("Re:Zero - Kara Hajimeru? Ep 1."),
            "Re-Zero - Kara Hajimeru- Ep 1"
        );
    }

    #[test]
    fn test_build_markdown_handles_empty_screenshots_without_panic() {
        let meta = sample_meta();
        let md = build_markdown("Custom Judul", &meta, &[])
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
        let md = build_markdown("Title", &meta, &shots).unwrap();
        assert!(md.contains("| [![Screenshot](https://thumb/1.jpg)](https://full/1.jpg) | [![Screenshot](https://full/2.jpg)](https://full/2.jpg) |"));
        assert!(md.contains("| [![Screenshot](https://thumb/3.jpg)](https://full/3.jpg) |  |"));
    }
}
