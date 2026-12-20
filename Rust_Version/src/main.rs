mod markdown;
mod parser;
mod screenshot;
mod ui;
mod when_done;
mod win_dialog;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use chrono::Local;

use crate::markdown::{
    build_markdown, detect_video_identity, format_episode_title, sanitize_filename, UploadedShot,
    VideoIdentity,
};
use crate::parser::parse_media;
use crate::screenshot::{take_screenshots, upload_by_server_with_session, ImageProvider, UploadSession};
use crate::when_done::{execute_when_done, WhenDoneAction};

const SCREENSHOT_COUNT: usize = 6;

#[derive(Debug, Clone)]
struct VideoJob {
    path: PathBuf,
    identity: VideoIdentity,
}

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
        if process_batch(&initial_targets, &mut reader, &mut last_dir) {
            return;
        }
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

        let as_path = PathBuf::from(&cleaned);
        if as_path.exists() {
            update_last_dir(&as_path, &mut last_dir);
            if process_batch(&[as_path], &mut reader, &mut last_dir) {
                break;
            }
            continue;
        }

        match lower.as_str() {
            "1" | "o" | "open" | "file" => {
                ui::print_info("Membuka Dialog File OS (bisa pilih 1 atau banyak file .mkv)...");
                match win_dialog::pick_video_files(last_dir.as_deref()) {
                    Ok(Some(paths)) => {
                        if let Some(first) = paths.first() {
                            update_last_dir(first, &mut last_dir);
                        }
                        if process_batch(&paths, &mut reader, &mut last_dir) {
                            break;
                        }
                    }
                    Ok(None) => ui::print_warning("Pemilihan file video dibatalkan."),
                    Err(e) => ui::print_error(&format!("Gagal membuka dialog file: {e}")),
                }
            }
            "2" | "f" | "folder" | "dir" => {
                ui::print_info("Membuka Dialog Folder OS (bisa pilih 1 atau banyak folder sekaligus)...");
                match win_dialog::pick_folders(last_dir.as_deref()) {
                    Ok(Some(dir_paths)) => {
                        if let Some(first) = dir_paths.first() {
                            update_last_dir(first, &mut last_dir);
                        }
                        if process_batch(&dir_paths, &mut reader, &mut last_dir) {
                            break;
                        }
                    }
                    Ok(None) => ui::print_warning("Pemilihan folder dibatalkan."),
                    Err(e) => ui::print_error(&format!("Gagal membuka dialog folder: {e}")),
                }
            }
            _ => {
                let multi_targets = parse_drag_drop_targets(&raw);
                if let Some(first) = multi_targets.first() {
                    update_last_dir(first, &mut last_dir);
                }
                if process_batch(&multi_targets, &mut reader, &mut last_dir) {
                    break;
                }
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

/// Memisahkan input baris yang berisi satu atau banyak path hasil Drag & Drop (mis. `"D:\A" "D:\B"`).
pub fn parse_drag_drop_targets(raw: &str) -> Vec<PathBuf> {
    let single = clean_drag_drop_input(raw);
    if !single.is_empty() && Path::new(&single).exists() {
        return vec![PathBuf::from(single)];
    }

    let trimmed = raw.trim();
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut quote_char: Option<char> = None;

    for ch in trimmed.chars() {
        match quote_char {
            Some(q) => {
                if ch == q {
                    quote_char = None;
                } else {
                    cur.push(ch);
                }
            }
            None => {
                if ch == '"' || ch == '\'' {
                    quote_char = Some(ch);
                } else if ch.is_whitespace() {
                    if !cur.is_empty() {
                        if cur != "&" {
                            tokens.push(cur.clone());
                        }
                        cur.clear();
                    }
                } else {
                    cur.push(ch);
                }
            }
        }
    }
    if !cur.is_empty() && cur != "&" {
        tokens.push(cur);
    }

    let paths: Vec<PathBuf> = tokens
        .into_iter()
        .map(|t| clean_drag_drop_input(&t))
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .collect();

    if paths.is_empty() && !single.is_empty() {
        vec![PathBuf::from(single)]
    } else {
        paths
    }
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
            #[cfg(windows)]
            let mut decoded_str = decoded.into_owned();
            #[cfg(windows)]
            if decoded_str.starts_with('/') && decoded_str.as_bytes().get(2) == Some(&b':') {
                decoded_str.remove(0);
            }
            #[cfg(not(windows))]
            let decoded_str = decoded.into_owned();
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

fn is_mkv_video(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("mkv"))
        .unwrap_or(false)
}

fn collect_mkv_in_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = fs::read_dir(dir) {
        let mut videos: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && is_mkv_video(p))
            .collect();
        videos.sort();
        out.extend(videos);
    }
}

/// Mengumpulkan seluruh file `.mkv` dari daftar file/folder.
/// Jika folder terpilih berisi sub-folder `*_Mkv`, sistem otomatis memindai sub-folder tersebut.
fn collect_mkv_videos(targets: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut files = Vec::new();

    let mut push_unique = |p: PathBuf| {
        if seen.insert(p.clone()) {
            files.push(p);
        }
    };

    for target in targets {
        let Ok(meta) = fs::metadata(target) else {
            ui::print_error(&format!("Gagal membaca path: {}", target.display()));
            continue;
        };

        if meta.is_dir() {
            let mut direct_mkvs = Vec::new();
            collect_mkv_in_dir(target, &mut direct_mkvs);
            for p in direct_mkvs {
                push_unique(p);
            }

            // Cek sub-folder 1 level (prioritaskan folder berakhiran `_Mkv`, abaikan `_Mp4`)
            if let Ok(entries) = fs::read_dir(target) {
                let mut subdirs: Vec<PathBuf> = entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect();
                subdirs.sort();

                let mkv_named_dirs: Vec<PathBuf> = subdirs
                    .iter()
                    .filter(|d| {
                        d.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| n.to_ascii_lowercase().ends_with("_mkv"))
                            .unwrap_or(false)
                    })
                    .cloned()
                    .collect();

                let dirs_to_scan = if !mkv_named_dirs.is_empty() {
                    mkv_named_dirs
                } else {
                    subdirs
                        .into_iter()
                        .filter(|d| {
                            d.file_name()
                                .and_then(|n| n.to_str())
                                .map(|n| !n.to_ascii_lowercase().ends_with("_mp4"))
                                .unwrap_or(true)
                        })
                        .collect()
                };

                for sub in dirs_to_scan {
                    let mut sub_mkvs = Vec::new();
                    collect_mkv_in_dir(&sub, &mut sub_mkvs);
                    for p in sub_mkvs {
                        push_unique(p);
                    }
                }
            }
        } else if is_mkv_video(target) {
            push_unique(target.clone());
        } else {
            ui::print_warning(&format!(
                "Melewati {} (hanya mendukung file .mkv)",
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

/// Menjalankan alur batch otomatis ("tinggal tidur"):
/// 1) Scan seluruh `.mkv` dan deteksi seri/season/episode
/// 2) Minta judul per seri, pilihan server screenshot, folder penyimpanan OS, dan aksi When Done
/// 3) Eksekusi seluruh antrean tanpa intervensi hingga selesai
/// Mengembalikan `true` jika aplikasi harus langsung ditutup (`Quit` / `Shutdown`).
fn process_batch<R: BufRead>(
    targets: &[PathBuf],
    reader: &mut R,
    last_dir: &mut Option<PathBuf>,
) -> bool {
    let files = collect_mkv_videos(targets);
    if files.is_empty() {
        ui::print_warning("Tidak ada file video (.mkv) yang ditemukan untuk diproses.");
        return false;
    }

    let mut jobs: Vec<VideoJob> = files
        .into_iter()
        .map(|path| {
            let identity = detect_video_identity(&path);
            VideoJob { path, identity }
        })
        .collect();

    // Urutkan rapi berdasarkan seri, season, lalu nomor episode
    jobs.sort_by(|a, b| {
        a.identity
            .series_key
            .cmp(&b.identity.series_key)
            .then_with(|| a.identity.season.cmp(&b.identity.season))
            .then_with(|| {
                a.identity
                    .episode_num
                    .unwrap_or(u32::MAX)
                    .cmp(&b.identity.episode_num.unwrap_or(u32::MAX))
            })
            .then_with(|| a.path.cmp(&b.path))
    });

    // Susun ringkasan seri & season yang terdeteksi
    let mut summary_map: BTreeMap<String, BTreeMap<u32, usize>> = BTreeMap::new();
    let mut series_order: Vec<String> = Vec::new();
    let mut series_counts: HashMap<String, usize> = HashMap::new();
    for job in &jobs {
        if !series_counts.contains_key(&job.identity.series_key) {
            series_order.push(job.identity.series_key.clone());
        }
        *series_counts
            .entry(job.identity.series_key.clone())
            .or_insert(0) += 1;
        *summary_map
            .entry(job.identity.series_key.clone())
            .or_default()
            .entry(job.identity.season)
            .or_insert(0) += 1;
    }

    ui::print_detected_batch(&summary_map, jobs.len());

    // 1. Input judul sekali per grup seri (Season 1 & Season 2+ otomatis dikenali dari kode seri yang sama)
    println!();
    let mut series_titles: HashMap<String, String> = HashMap::new();
    for key in &series_order {
        let count = series_counts.get(key).copied().unwrap_or(0);
        ui::print_sub_prompt(
            &format!("Masukkan Judul Anime untuk seri [{key}] ({count} file MKV)"),
            "(Kosongkan = otomatis)",
        );
        let input_title = read_line_trimmed(reader).unwrap_or_default();
        if !input_title.is_empty() {
            if let Some(seasons) = summary_map.get(key) {
                for season in seasons.keys() {
                    let preview = if *season > 1 {
                        format!("{input_title} Season {season} Episode 1")
                    } else {
                        format!("{input_title} Episode 1")
                    };
                    println!(
                        "     {} Season {} → {}",
                        ui::style_muted("Format judul"),
                        season,
                        ui::style_accent(&format!("# {preview}"))
                    );
                }
            }
        }
        series_titles.insert(key.clone(), input_title);
    }

    // 2. Pilih Server Screenshot
    ui::print_server_menu();
    let server_choice = read_line_trimmed(reader).unwrap_or_default();
    let provider = ImageProvider::from_choice(&server_choice);
    println!(
        "     {} {}",
        ui::style_muted("Server dipilih:"),
        ui::style_provider(provider.display_name())
    );

    // 3. Pilih Folder Penyimpanan Output lewat Dialog OS (sebelum eksekusi dimulai)
    let default_hint_dir = targets
        .first()
        .and_then(|p| if p.is_dir() { Some(p.as_path()) } else { p.parent() })
        .or(last_dir.as_deref());

    let Some(output_dir) = choose_output_directory_interactive(default_hint_dir, reader) else {
        ui::print_warning("Pemrosesan batch dibatalkan sebelum dimulai.");
        return false;
    };
    *last_dir = Some(output_dir.clone());

    // 4. Pilih aksi When Done
    ui::print_when_done_menu();
    let when_done_choice = read_line_trimmed(reader).unwrap_or_default();
    let when_done = WhenDoneAction::from_choice(&when_done_choice);
    println!(
        "     {} {}",
        ui::style_muted("When Done:"),
        when_done.display_name().bright_white_bold()
    );

    // 5. Eksekusi otomatis seluruh antrean ("Mode Tinggal Tidur")
    println!();
    ui::print_info(&format!(
        "Memulai eksekusi otomatis {} file MKV → {} (When Done: {})",
        jobs.len(),
        output_dir.display(),
        when_done.display_name()
    ));

    let total = jobs.len();
    let mut upload_session = UploadSession::new();
    let mut ok_count = 0usize;
    let mut failed_items: Vec<(PathBuf, String)> = Vec::new();

    for (idx, job) in jobs.iter().enumerate() {
        let custom_series_title = series_titles
            .get(&job.identity.series_key)
            .map(String::as_str)
            .unwrap_or("");

        match process_single_job(
            idx + 1,
            total,
            job,
            custom_series_title,
            provider,
            &mut upload_session,
            &output_dir,
        ) {
            Ok(()) => ok_count += 1,
            Err(err) => {
                ui::print_error(&format!("Gagal memproses {}: {err}", job.path.display()));
                failed_items.push((job.path.clone(), err));
            }
        }
    }

    ui::print_batch_summary(ok_count, total, &output_dir, &failed_items, when_done);
    execute_when_done(when_done)
}

fn choose_output_directory_interactive<R: BufRead>(
    initial_dir: Option<&Path>,
    reader: &mut R,
) -> Option<PathBuf> {
    loop {
        println!();
        ui::print_info("Membuka Dialog Folder OS untuk memilih lokasi penyimpanan semua file .md...");
        match win_dialog::pick_output_folder(initial_dir) {
            Ok(Some(chosen)) => {
                if let Err(e) = fs::create_dir_all(&chosen) {
                    ui::print_error(&format!("Gagal menyiapkan folder {}: {e}", chosen.display()));
                } else {
                    ui::print_success(&format!("Folder penyimpanan: {}", chosen.display()));
                    return Some(chosen);
                }
            }
            Ok(None) => {
                ui::print_warning("Pemilihan folder penyimpanan dibatalkan.");
            }
            Err(e) => {
                ui::print_error(&format!("Gagal membuka Dialog Folder OS: {e}"));
            }
        }

        let fallback_dir = initial_dir
            .unwrap_or_else(|| Path::new("."))
            .join("JinwooDescriptions_Output");
        println!("     [1] Buka ulang Dialog Folder OS");
        println!("     [2] Ketik path folder tujuan secara manual");
        println!(
            "     [3] Gunakan folder default ({})",
            fallback_dir.display()
        );
        println!("     [4] Batalkan proses batch");
        ui::print_sub_prompt("Pilihan folder penyimpanan", "[1/2/3/4]");
        let choice = read_line_trimmed(reader).unwrap_or_default();
        match choice.trim() {
            "2" => {
                ui::print_sub_prompt("Path folder penyimpanan", "(Drag & Drop atau ketik path)");
                let custom = clean_drag_drop_input(&read_line_trimmed(reader).unwrap_or_default());
                if custom.is_empty() {
                    continue;
                }
                let p = PathBuf::from(custom);
                match fs::create_dir_all(&p) {
                    Ok(()) => {
                        ui::print_success(&format!("Folder penyimpanan: {}", p.display()));
                        return Some(p);
                    }
                    Err(e) => ui::print_error(&format!("Gagal membuat folder: {e}")),
                }
            }
            "3" => match fs::create_dir_all(&fallback_dir) {
                Ok(()) => {
                    ui::print_success(&format!(
                        "Folder penyimpanan: {}",
                        fallback_dir.display()
                    ));
                    return Some(fallback_dir);
                }
                Err(e) => ui::print_error(&format!("Gagal membuat folder default: {e}")),
            },
            "4" => return None,
            _ => continue,
        }
    }
}

fn process_single_job(
    idx: usize,
    total: usize,
    job: &VideoJob,
    custom_series_title: &str,
    provider: ImageProvider,
    upload_session: &mut UploadSession,
    output_dir: &Path,
) -> Result<(), String> {
    ui::print_video_header(idx, total, &job.path);

    let sp_probe = ui::create_spinner("Membaca metadata video (ffprobe)...");
    let meta = match parse_media(&job.path) {
        Ok(m) => {
            sp_probe.finish_and_clear();
            ui::print_success("Metadata ffprobe berhasil dibaca!");
            m
        }
        Err(e) => {
            sp_probe.finish_and_clear();
            return Err(format!("Gagal parse media: {e}"));
        }
    };
    ui::print_media_summary(&meta);

    println!();
    let pb_shot = ui::create_progress_bar(
        SCREENSHOT_COUNT as u64,
        "Mengambil 12 Gambar (6 Full + 6 Thumb)",
    );
    let (_temp_guard, shot_pairs) =
        match take_screenshots(&job.path, meta.duration_sec, SCREENSHOT_COUNT, |done, _| {
            pb_shot.set_position(done as u64);
        }) {
            Ok(res) => {
                pb_shot.finish_and_clear();
                ui::print_success("12 gambar screenshot berhasil diambil!");
                res
            }
            Err(e) => {
                pb_shot.finish_and_clear();
                return Err(format!("Gagal ambil screenshot: {e}"));
            }
        };

    println!();
    let active_start = upload_session.effective_provider(provider);
    ui::print_step(&format!(
        "Mengunggah screenshot ke {}...",
        ui::style_provider(active_start.display_name())
    ));

    let mut uploaded_shots: Vec<UploadedShot> = Vec::with_capacity(shot_pairs.len());
    let mut all_full_urls: Vec<String> = Vec::new();
    let mut full_ok = 0usize;
    let mut thumb_ok = 0usize;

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
        let full_url = match upload_by_server_with_session(full_path, provider, upload_session) {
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
        match upload_by_server_with_session(thumb_path, provider, upload_session) {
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

    let final_title =
        format_episode_title(&job.path, custom_series_title, &meta, &job.identity);
    let md_content = build_markdown(&final_title, &meta, &uploaded_shots)
        .map_err(|e| format!("Gagal membuat markdown: {e}"))?;

    let safe_name = sanitize_filename(&final_title);
    let out_file = output_dir.join(format!("{safe_name}.md"));

    fs::write(&out_file, md_content.as_bytes())
        .map_err(|e| format!("Gagal menyimpan {}: {e}", out_file.display()))?;

    save_history(output_dir, &job.path, &all_full_urls);
    ui::print_completion_card(&out_file, full_ok, thumb_ok, shot_pairs.len());

    Ok(())
}

fn save_history(out_dir: &Path, video_file: &Path, urls: &[String]) {
    let history_file = out_dir.join("history_upload.log");
    let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&history_file)
    else {
        ui::print_warning("Gagal membuka/membuat history_upload.log");
        return;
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

    let _ = f.write_all(content.as_bytes());
}

trait StrBoldExt {
    fn bright_white_bold(&self) -> colored::ColoredString;
}

impl StrBoldExt for str {
    fn bright_white_bold(&self) -> colored::ColoredString {
        use colored::Colorize;
        self.bright_white().bold()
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

    #[test]
    fn test_parse_multiple_drag_drop_folders() {
        let input = r#""D:\Anime\JinwooStream_QWASER_01-06_Mkv" "D:\Anime\JinwooStream_QWASER_S2_01-06_Mkv""#;
        let targets = parse_drag_drop_targets(input);
        assert_eq!(targets.len(), 2);
        assert_eq!(
            targets[0],
            PathBuf::from(r"D:\Anime\JinwooStream_QWASER_01-06_Mkv")
        );
        assert_eq!(
            targets[1],
            PathBuf::from(r"D:\Anime\JinwooStream_QWASER_S2_01-06_Mkv")
        );
    }

    #[test]
    fn test_collect_mkv_skips_mp4_and_reads_mkv_subfolders() {
        let tmp = env::temp_dir().join(format!(
            "jinwoo_scan_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let mkv_sub = tmp.join("JinwooStream_QWASER_01-06_1080p_Mkv");
        let mp4_sub = tmp.join("JinwooStream_QWASER_01-06_1080p_Mp4");
        fs::create_dir_all(&mkv_sub).unwrap();
        fs::create_dir_all(&mp4_sub).unwrap();

        let mkv_file = mkv_sub.join("JinwooStream_QWASER_01_1080p.mkv");
        let mp4_file = mp4_sub.join("JinwooStream_QWASER_01_1080p.mp4");
        let stray_mp4 = tmp.join("stray.mp4");
        fs::write(&mkv_file, b"").unwrap();
        fs::write(&mp4_file, b"").unwrap();
        fs::write(&stray_mp4, b"").unwrap();

        let found = collect_mkv_videos(&[tmp.clone()]);
        assert_eq!(found, vec![mkv_file]);

        let _ = fs::remove_dir_all(&tmp);
    }
}
