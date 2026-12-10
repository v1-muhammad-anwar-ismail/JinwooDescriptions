mod markdown;
mod parser;
mod screenshot;
mod tokyotoshokan;
mod ui;
mod win_dialog;

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use chrono::Local;

use crate::markdown::{build_markdown, resolve_release_title, UploadedShot};
use crate::parser::parse_media;
use crate::screenshot::{take_screenshots, upload_by_server_with_session, ImageProvider, UploadSession};
use crate::tokyotoshokan::{
    get_tokyo_tosho_api_key, submit_to_tokyo_toshokan, upload_torrent_to_filebin,
};

const DEFAULT_STREAM_URL: &str = "https://v1.jinwoostream.lol";
const SCREENSHOT_COUNT: usize = 6;

fn main() {
    ui::init_console();
    ui::print_banner();

    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        ui::print_help();
        return;
    }
    if args.iter().any(|a| a == "-v" || a == "--version") {
        ui::print_info(&format!("JinwooDescription v{}", env!("CARGO_PKG_VERSION")));
        return;
    }

    let initial_targets = parse_cli_targets(&args);
    let mut last_dir: Option<PathBuf> = None;

    let stdin = io::stdin();
    let mut reader = stdin.lock();

    if !initial_targets.is_empty() {
        update_last_dir(&initial_targets[0], &mut last_dir);
        process_targets(&initial_targets, &mut reader, &mut last_dir);
    }

    loop {
        ui::print_main_menu();
        ui::print_prompt("❯");

        let Some(raw) = read_line_trimmed(&mut reader) else {
            break;
        };

        if raw.is_empty() {
            continue;
        }

        let cleaned = clean_drag_drop_input(&raw);
        let lower = cleaned.to_lowercase();

        if matches!(lower.as_str(), "keluar" | "exit" | "quit" | "q" | "0") {
            println!();
            ui::print_info("Terima kasih telah menggunakan JinwooDescriptions Bot. Sampai jumpa!");
            break;
        }

        // Cek path eksisting terlebih dahulu supaya nama folder/file bernama "1"/"2" tidak tertukar menu.
        let as_path = PathBuf::from(&cleaned);
        if as_path.exists() {
            update_last_dir(&as_path, &mut last_dir);
            process_targets(&[as_path], &mut reader, &mut last_dir);
            continue;
        }

        match lower.as_str() {
            "1" | "o" | "open" | "file" => {
                ui::print_info("Membuka Dialog File OS (bisa pilih 1 atau banyak video)...");
                match win_dialog::pick_video_files(last_dir.as_deref()) {
                    Ok(Some(paths)) => {
                        if let Some(first) = paths.first() {
                            update_last_dir(first, &mut last_dir);
                        }
                        process_targets(&paths, &mut reader, &mut last_dir);
                    }
                    Ok(None) => ui::print_warning("Pemilihan file video dibatalkan."),
                    Err(e) => ui::print_error(&format!("Gagal membuka dialog file: {e}")),
                }
            }
            "2" | "f" | "folder" | "dir" => {
                ui::print_info("Membuka Dialog Folder OS...");
                match win_dialog::pick_folder(last_dir.as_deref()) {
                    Ok(Some(dir_path)) => {
                        update_last_dir(&dir_path, &mut last_dir);
                        process_targets(&[dir_path], &mut reader, &mut last_dir);
                    }
                    Ok(None) => ui::print_warning("Pemilihan folder dibatalkan."),
                    Err(e) => ui::print_error(&format!("Gagal membuka dialog folder: {e}")),
                }
            }
            _ => {
                process_targets(&[as_path], &mut reader, &mut last_dir);
            }
        }
    }
}

fn parse_cli_targets(args: &[String]) -> Vec<PathBuf> {
    let mut targets = Vec::new();
    let mut i = 0;

    while i < args.len() {
        let arg = &args[i];
        if arg == "-path" || arg == "--path" {
            if i + 1 < args.len() {
                let p = clean_drag_drop_input(&args[i + 1]);
                if !p.is_empty() {
                    targets.push(PathBuf::from(p));
                }
                i += 2;
                continue;
            }
        } else if let Some(val) = arg
            .strip_prefix("--path=")
            .or_else(|| arg.strip_prefix("-path="))
        {
            let p = clean_drag_drop_input(val);
            if !p.is_empty() {
                targets.push(PathBuf::from(p));
            }
            i += 1;
            continue;
        } else if !arg.starts_with('-') {
            let p = clean_drag_drop_input(arg);
            if !p.is_empty() {
                targets.push(PathBuf::from(p));
            }
        }
        i += 1;
    }

    targets
}

/// Membersihkan input drag & drop dari tanda kutip, prefix `& '...'` PowerShell,
/// serta URI `file:///...` / backslash-escaped spaces di terminal Linux.
pub fn clean_drag_drop_input(raw: &str) -> String {
    let mut owned = raw.trim().to_string();

    if let Some(rest) = owned.strip_prefix('&') {
        let rest_trimmed = rest.trim_start();
        if rest_trimmed.starts_with('\'') || rest_trimmed.starts_with('"') {
            owned = rest_trimmed.to_string();
        }
    }

    loop {
        if (owned.starts_with('"') && owned.ends_with('"') && owned.len() >= 2)
            || (owned.starts_with('\'') && owned.ends_with('\'') && owned.len() >= 2)
        {
            owned = owned[1..owned.len() - 1].to_string();
        } else {
            break;
        }
    }

    // Tangani Drag & Drop URI pada Linux/Desktop (mis. file:///home/user/My%20Video.mkv)
    if let Some(uri_rest) = owned.strip_prefix("file://") {
        let path_part = uri_rest.strip_prefix("localhost").unwrap_or(uri_rest);
        if let Ok(decoded) = urlencoding::decode(path_part) {
            let mut decoded_str = decoded.into_owned();
            #[cfg(windows)]
            if decoded_str.starts_with('/') && decoded_str.as_bytes().get(2) == Some(&b':') {
                decoded_str.remove(0);
            }
            owned = decoded_str;
        }
    }

    #[cfg(not(windows))]
    {
        owned = owned.replace("\\ ", " ");
    }

    owned
        .trim()
        .trim_matches('"')
        .trim_matches('\'')
        .to_string()
}

fn is_supported_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| matches!(ext.to_ascii_lowercase().as_str(), "mp4" | "mkv"))
        .unwrap_or(false)
}

fn collect_video_files(targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();

    for target in targets {
        let Ok(meta) = fs::metadata(target) else {
            ui::print_error(&format!("Gagal membaca path: {}", target.display()));
            continue;
        };

        if meta.is_dir() {
            match fs::read_dir(target) {
                Ok(entries) => {
                    let mut dir_videos: Vec<PathBuf> = entries
                        .flatten()
                        .map(|e| e.path())
                        .filter(|p| p.is_file() && is_supported_video(p))
                        .collect();
                    dir_videos.sort();
                    files.extend(dir_videos);
                }
                Err(e) => {
                    ui::print_error(&format!(
                        "Gagal membaca folder {}: {e}",
                        target.display()
                    ));
                }
            }
        } else if is_supported_video(target) {
            files.push(target.clone());
        } else {
            ui::print_warning(&format!(
                "Melewati {} (hanya mendukung file .mp4 dan .mkv)",
                target.display()
            ));
        }
    }

    files
}

fn update_last_dir(path: &Path, last_dir: &mut Option<PathBuf>) {
    if path.is_dir() {
        *last_dir = Some(path.to_path_buf());
    } else if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            *last_dir = Some(parent.to_path_buf());
        }
    }
}

fn read_line_trimmed<R: BufRead>(reader: &mut R) -> Option<String> {
    let mut buf = String::new();
    match reader.read_line(&mut buf) {
        Ok(0) => None,
        Ok(_) => Some(buf.trim().to_string()),
        Err(_) => None,
    }
}

fn process_targets<R: BufRead>(
    targets: &[PathBuf],
    reader: &mut R,
    last_dir: &mut Option<PathBuf>,
) {
    let files = collect_video_files(targets);
    if files.is_empty() {
        ui::print_warning("Tidak ada file video (.mp4/.mkv) yang ditemukan untuk diproses.");
        return;
    }

    println!();
    ui::print_info(&format!(
        "Ditemukan {} file video untuk diproses.",
        files.len()
    ));

    let total = files.len();
    for (idx, file) in files.iter().enumerate() {
        process_single_video(idx + 1, total, file, reader, last_dir);
    }
}

fn process_single_video<R: BufRead>(
    idx: usize,
    total: usize,
    file: &Path,
    reader: &mut R,
    last_dir: &mut Option<PathBuf>,
) {
    ui::print_video_header(idx, total, file);

    println!();
    ui::print_sub_prompt("Masukkan Judul Anime", "(Kosongkan = otomatis dari nama file)");
    let custom_title = read_line_trimmed(reader).unwrap_or_default();

    ui::print_sub_prompt(
        "Masukkan URL Streaming/DDL JinwooStream",
        &format!("(Enter = {DEFAULT_STREAM_URL})"),
    );
    let url_input = read_line_trimmed(reader).unwrap_or_default();
    let custom_url = if url_input.is_empty() {
        DEFAULT_STREAM_URL.to_string()
    } else {
        url_input
    };
    println!(
        "     {} {}",
        ui::style_muted("URL aktif:"),
        ui::style_url(&custom_url)
    );

    ui::print_server_menu();
    let server_choice = read_line_trimmed(reader).unwrap_or_default();
    let provider = ImageProvider::from_choice(&server_choice);
    println!(
        "     {} {}",
        ui::style_muted("Server dipilih:"),
        ui::style_provider(provider.display_name())
    );
    println!();

    // 1. Baca metadata via ffprobe
    let sp_probe = ui::create_spinner("Membaca metadata video (ffprobe)...");
    let meta = match parse_media(file) {
        Ok(m) => {
            sp_probe.finish_and_clear();
            ui::print_success("Metadata ffprobe berhasil dibaca!");
            m
        }
        Err(e) => {
            sp_probe.finish_and_clear();
            ui::print_error(&format!("Gagal parse media: {e}"));
            return;
        }
    };
    ui::print_media_summary(&meta);

    // 2. Ambil 6 Full-Res + 6 Thumbnail screenshot via ffmpeg
    println!();
    let pb_shot = ui::create_progress_bar(
        SCREENSHOT_COUNT as u64,
        "Mengambil 12 Gambar (6 Full + 6 Thumb)",
    );
    let (_temp_guard, shot_pairs) =
        match take_screenshots(file, meta.duration_sec, SCREENSHOT_COUNT, |done, _| {
            pb_shot.set_position(done as u64);
        }) {
            Ok(res) => {
                pb_shot.finish_and_clear();
                ui::print_success("12 gambar screenshot berhasil diambil!");
                res
            }
            Err(e) => {
                pb_shot.finish_and_clear();
                ui::print_error(&format!("Gagal ambil screenshot: {e}"));
                return;
            }
        };

    // 3. Upload Full-Res + Thumbnail ke server pilihan (dengan auto-fallback)
    println!();
    ui::print_step(&format!(
        "Mengunggah screenshot ke {}...",
        ui::style_provider(provider.display_name())
    ));

    let mut uploaded_shots: Vec<UploadedShot> = Vec::with_capacity(shot_pairs.len());
    let mut all_full_urls: Vec<String> = Vec::new();
    let mut full_ok = 0usize;
    let mut thumb_ok = 0usize;
    let mut upload_session = UploadSession::new();

    for (i, (full_path, _)) in shot_pairs.iter().enumerate() {
        if i > 0 {
            thread::sleep(Duration::from_secs(1));
        }
        let active_provider = upload_session.effective_provider(provider);
        let sp = ui::create_spinner(&format!(
            "Uploading Full-Res {}/{} ke {}...",
            i + 1,
            shot_pairs.len(),
            active_provider.display_name()
        ));
        let full_url = match upload_by_server_with_session(full_path, provider, &mut upload_session)
        {
            Ok((url, host)) => {
                sp.finish_and_clear();
                ui::print_upload_success("Full-Res", i + 1, shot_pairs.len(), host, &url);
                full_ok += 1;
                all_full_urls.push(url.clone());
                Some(url)
            }
            Err(e) => {
                sp.finish_and_clear();
                ui::print_upload_error("Full-Res", i + 1, shot_pairs.len(), &e.to_string());
                None
            }
        };
        uploaded_shots.push(UploadedShot {
            full_url,
            thumb_url: None,
        });
    }

    for (i, (_, thumb_path)) in shot_pairs.iter().enumerate() {
        thread::sleep(Duration::from_secs(1));
        let active_provider = upload_session.effective_provider(provider);
        let sp = ui::create_spinner(&format!(
            "Uploading Thumbnail {}/{} ke {}...",
            i + 1,
            shot_pairs.len(),
            active_provider.display_name()
        ));
        match upload_by_server_with_session(thumb_path, provider, &mut upload_session) {
            Ok((url, host)) => {
                sp.finish_and_clear();
                ui::print_upload_success("Thumbnail", i + 1, shot_pairs.len(), host, &url);
                thumb_ok += 1;
                uploaded_shots[i].thumb_url = Some(url);
            }
            Err(e) => {
                sp.finish_and_clear();
                ui::print_upload_error("Thumbnail", i + 1, shot_pairs.len(), &e.to_string());
            }
        }
    }

    // 4. Generate Markdown
    println!();
    ui::print_step("Meracik template Markdown...");
    let md_content = match build_markdown(file, &custom_title, &custom_url, &meta, &uploaded_shots)
    {
        Ok(md) => md,
        Err(e) => {
            ui::print_error(&format!("Gagal membuat markdown: {e}"));
            return;
        }
    };

    // 5. Simpan Markdown melalui Windows OS Save File Dialog (bebas ubah path & nama file!)
    let base_name = file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("release");
    let default_md_name = format!("{base_name}_description.md");
    let initial_save_dir = file.parent().or(last_dir.as_deref());

    let (saved_md_path, history_path) =
        save_markdown_interactive(file, initial_save_dir, &default_md_name, &md_content, &all_full_urls, reader);

    // 6. Opsional Upload ke Tokyo Toshokan (bisa Drag & Drop atau Open File Dialog Windows!)
    let (torrent_url_opt, tt_resp_opt) = handle_tokyo_toshokan(
        file,
        &custom_title,
        &custom_url,
        &meta,
        last_dir.as_deref(),
        reader,
    );

    ui::print_completion_card(
        saved_md_path.as_deref(),
        history_path.as_deref(),
        full_ok,
        thumb_ok,
        shot_pairs.len(),
        torrent_url_opt.as_deref(),
        tt_resp_opt.as_deref(),
    );
}

fn save_markdown_interactive<R: BufRead>(
    video_file: &Path,
    initial_save_dir: Option<&Path>,
    default_md_name: &str,
    md_content: &str,
    full_urls: &[String],
    reader: &mut R,
) -> (Option<PathBuf>, Option<PathBuf>) {
    loop {
        ui::print_info("Membuka Dialog Save File OS (bebas pilih folder & nama file)...");
        match win_dialog::save_markdown_dialog(initial_save_dir, default_md_name) {
            Ok(Some(chosen_path)) => {
                if let Some(parent) = chosen_path.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                match fs::write(&chosen_path, md_content.as_bytes()) {
                    Ok(()) => {
                        ui::print_success(&format!(
                            "Markdown berhasil disimpan ke: {}",
                            chosen_path.display()
                        ));
                        let hist = save_history(
                            chosen_path.parent().unwrap_or_else(|| Path::new(".")),
                            video_file,
                            full_urls,
                        );
                        return (Some(chosen_path), hist);
                    }
                    Err(e) => {
                        ui::print_error(&format!("Gagal menulis file markdown: {e}"));
                    }
                }
            }
            Ok(None) => {
                ui::print_warning("Dialog Save File dibatalkan.");
            }
            Err(e) => {
                ui::print_error(&format!("Gagal membuka Save File Dialog: {e}"));
            }
        }

        // Recovery options jika Save Dialog dibatalkan / tidak tersedia (mis. terminal headless Linux)
        let sep = std::path::MAIN_SEPARATOR;
        println!("     [1] Buka ulang Dialog Save File OS");
        println!(
            "     [2] Simpan cepat ke folder default (<video_dir>{sep}<nama>{sep}{default_md_name})"
        );
        println!("     [3] Ketik path & nama file penyimpanan secara manual");
        println!("     [4] Lewati penyimpanan file Markdown");
        ui::print_sub_prompt("Pilihan penyimpanan", "[1/2/3/4]");
        let choice = read_line_trimmed(reader).unwrap_or_default();
        match choice.trim() {
            "2" => {
                let stem = video_file
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("release");
                let out_dir = video_file
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(stem);
                if let Err(e) = fs::create_dir_all(&out_dir) {
                    ui::print_error(&format!("Gagal membuat folder default: {e}"));
                    continue;
                }
                let out_file = out_dir.join(default_md_name);
                match fs::write(&out_file, md_content.as_bytes()) {
                    Ok(()) => {
                        ui::print_success(&format!(
                            "Markdown disimpan ke: {}",
                            out_file.display()
                        ));
                        let hist = save_history(&out_dir, video_file, full_urls);
                        return (Some(out_file), hist);
                    }
                    Err(e) => {
                        ui::print_error(&format!("Gagal menyimpan ke folder default: {e}"));
                    }
                }
            }
            "3" => {
                ui::print_sub_prompt("Path lengkap tujuan", "(mis. /home/user/ep01.md)");
                let custom = clean_drag_drop_input(&read_line_trimmed(reader).unwrap_or_default());
                if custom.is_empty() {
                    continue;
                }
                let out_file = PathBuf::from(custom);
                if let Some(parent) = out_file.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                match fs::write(&out_file, md_content.as_bytes()) {
                    Ok(()) => {
                        ui::print_success(&format!(
                            "Markdown disimpan ke: {}",
                            out_file.display()
                        ));
                        let hist = save_history(
                            out_file.parent().unwrap_or_else(|| Path::new(".")),
                            video_file,
                            full_urls,
                        );
                        return (Some(out_file), hist);
                    }
                    Err(e) => {
                        ui::print_error(&format!("Gagal menulis file: {e}"));
                    }
                }
            }
            "4" => return (None, None),
            _ => continue,
        }
    }
}

fn save_history(out_dir: &Path, video_file: &Path, urls: &[String]) -> Option<PathBuf> {
    let history_file = out_dir.join("history_upload.log");
    let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&history_file)
    else {
        ui::print_warning("Gagal membuka/membuat history_upload.log");
        return None;
    };

    let timestamp = Local::now().format("%Y-%m-%d %H:%M:%S");
    let base_name = video_file
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("video");

    let mut content = format!("[{timestamp}] {base_name}\n");
    for u in urls {
        content.push_str(&format!("  - {u}\n"));
    }
    content.push('\n');

    if f.write_all(content.as_bytes()).is_ok() {
        Some(history_file)
    } else {
        None
    }
}

fn handle_tokyo_toshokan<R: BufRead>(
    video_file: &Path,
    custom_title: &str,
    custom_url: &str,
    meta: &crate::parser::MediaMetadata,
    initial_dir: Option<&Path>,
    reader: &mut R,
) -> (Option<String>, Option<String>) {
    println!();
    ui::print_step("[OPSIONAL] OTOMATIS UPLOAD KE TOKYO TOSHOKAN");
    println!(
        "     {}",
        ui::style_muted("Seret (Drag & Drop) file .torrent ke sini, ketik 'open' untuk buka Dialog File OS, atau tekan Enter/'skip' untuk lewati.")
    );
    ui::print_sub_prompt("File .torrent", "[Drag & Drop / open / skip]");

    let input = read_line_trimmed(reader).unwrap_or_default();
    let cleaned = clean_drag_drop_input(&input);
    let lower = cleaned.to_lowercase();

    if cleaned.is_empty() || lower == "skip" || lower == "s" {
        return (None, None);
    }

    let torrent_path = if matches!(lower.as_str(), "open" | "browse" | "1" | "o") && !Path::new(&cleaned).exists() {
        match win_dialog::pick_torrent_file(video_file.parent().or(initial_dir)) {
            Ok(Some(p)) => p,
            Ok(None) => {
                ui::print_warning("Pemilihan file .torrent dibatalkan.");
                return (None, None);
            }
            Err(e) => {
                ui::print_error(&format!("Gagal membuka dialog file .torrent: {e}"));
                return (None, None);
            }
        }
    } else {
        PathBuf::from(&cleaned)
    };

    if !torrent_path.is_file() {
        ui::print_error(&format!(
            "File torrent tidak ditemukan: {}",
            torrent_path.display()
        ));
        return (None, None);
    }

    let sp_up = ui::create_spinner("[1/2] Mengunggah file .torrent ke Filebin...");
    let torrent_url = match upload_torrent_to_filebin(&torrent_path) {
        Ok(url) => {
            sp_up.finish_and_clear();
            ui::print_torrent_url_success(&url);
            url
        }
        Err(e) => {
            sp_up.finish_and_clear();
            ui::print_error(&format!("Gagal upload file torrent: {e}"));
            return (None, None);
        }
    };

    let Some(api_key) = get_tokyo_tosho_api_key() else {
        ui::print_error("API key Tokyo Toshokan belum diisi di tokyotosho_key.txt atau env TOKYOTOSHO_API_KEY.");
        return (Some(torrent_url), None);
    };

    let sp_tt = ui::create_spinner("[2/2] Mengirim data rilis ke Tokyo Toshokan API...");

    let final_title = resolve_release_title(video_file, custom_title, meta);
    let tt_comment = format!("{final_title} - Watch/DDL at JinwooStream!");

    match submit_to_tokyo_toshokan(&torrent_url, &tt_comment, custom_url, &api_key) {
        Ok(resp) => {
            sp_tt.finish_and_clear();
            ui::print_success(&format!("Berhasil dipublikasikan ke Tokyo Toshokan! ({resp})"));
            (Some(torrent_url), Some(resp))
        }
        Err(e) => {
            sp_tt.finish_and_clear();
            ui::print_error(&format!("Gagal submit ke Tokyo Toshokan: {e}"));
            (Some(torrent_url), None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clean_drag_drop_input() {
        assert_eq!(
            clean_drag_drop_input(r#""D:\Anime Folder\Ep 01.mkv""#),
            r"D:\Anime Folder\Ep 01.mkv"
        );
        assert_eq!(
            clean_drag_drop_input(r#"& 'D:\Anime Folder\Ep 01.mkv'"#),
            r"D:\Anime Folder\Ep 01.mkv"
        );
        assert_eq!(
            clean_drag_drop_input("file:///home/jinwoo/My%20Anime/Ep%2001.mkv"),
            "/home/jinwoo/My Anime/Ep 01.mkv"
        );
        #[cfg(windows)]
        assert_eq!(
            clean_drag_drop_input("file:///D:/Anime%20Folder/Ep%2001.mkv"),
            "D:/Anime Folder/Ep 01.mkv"
        );
        assert_eq!(clean_drag_drop_input("  open  "), "open");
    }
}
