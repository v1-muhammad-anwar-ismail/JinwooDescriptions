use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write};
use std::path::{Path, PathBuf};

use colored::{ColoredString, Colorize};
use indicatif::{ProgressBar, ProgressStyle};

use crate::markdown::normalize_video_codec;
use crate::parser::MediaMetadata;
use crate::when_done::WhenDoneAction;

/// Mengaktifkan mode UTF-8 (CP 65001) dan ANSI Virtual Terminal pada Windows Console
/// agar warna TrueColor, ikon Unicode, dan box-drawing tampil tajam di CMD/PowerShell/WT.
pub fn init_console() {
    #[cfg(windows)]
    unsafe {
        use winapi::um::consoleapi::{GetConsoleMode, SetConsoleMode};
        use winapi::um::processenv::GetStdHandle;
        use winapi::um::winbase::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE};
        use winapi::um::wincon::{
            SetConsoleCP, SetConsoleOutputCP, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
        };

        SetConsoleOutputCP(65001);
        SetConsoleCP(65001);

        for handle_id in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let handle = GetStdHandle(handle_id);
            if !handle.is_null() {
                let mut mode = 0;
                if GetConsoleMode(handle, &mut mode) != 0 {
                    let _ = SetConsoleMode(handle, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);
                }
            }
        }
    }

    if io::stdout().is_terminal() {
        colored::control::set_override(true);
    }
}

/// Warna Hijau Toska (Turquoise) khusus untuk semua URL agar langsung menonjol.
pub fn style_url(url: &str) -> ColoredString {
    url.truecolor(45, 212, 191).bold().underline()
}

/// Warna Cyan khusus untuk nama Provider hosting gambar.
pub fn style_provider(name: &str) -> ColoredString {
    name.bright_cyan().bold()
}

pub fn style_accent(text: &str) -> ColoredString {
    text.truecolor(167, 139, 250).bold()
}

pub fn style_border(text: &str) -> ColoredString {
    text.truecolor(139, 92, 246)
}

pub fn style_path(text: &str) -> ColoredString {
    text.truecolor(147, 197, 253).bold()
}

pub fn style_muted(text: &str) -> ColoredString {
    text.truecolor(148, 163, 184)
}

pub fn print_help() {
    println!();
    println!(
        "  {} {}",
        "Penggunaan:".bright_white().bold(),
        "JinwooDescription.exe [OPSI | PATH_VIDEO_ATAU_FOLDER...]".truecolor(45, 212, 191)
    );
    println!();
    println!("  {}", "Opsi CLI:".bright_white().bold());
    println!(
        "    {}   Proses file video atau folder tertentu langsung saat startup",
        format!("{:<14}", "--path <PATH>").bright_cyan()
    );
    println!(
        "    {}   Tampilkan bantuan ini",
        format!("{:<14}", "-h, --help").bright_cyan()
    );
    println!(
        "    {}   Tampilkan versi aplikasi",
        format!("{:<14}", "-v, --version").bright_cyan()
    );
    println!();
    println!("  {}", "Fitur Interaktif:".bright_white().bold());
    println!("    • Drag & Drop file .mkv atau multi-folder langsung ke jendela CLI atau icon aplikasi");
    #[cfg(windows)]
    {
        println!("    • Pilih file .mkv atau banyak folder lewat Windows Explorer bawaan OS (ketik 1 / 2)");
        println!("    • Simpan otomatis seluruh file .md ke folder tujuan & aksi When Done");
    }
    #[cfg(not(windows))]
    {
        println!("    • Pilih file .mkv atau banyak folder lewat Dialog File Linux / Zenity / KDialog (ketik 1 / 2)");
        println!("    • Simpan otomatis seluruh file .md ke folder tujuan & aksi When Done");
    }
}

pub fn print_success(msg: &str) {
    println!("  {} {}", "[✓ SUKSES]".bright_green().bold(), msg.bright_green());
}

pub fn print_error(msg: &str) {
    println!("  {} {}", "[✗ ERROR]".bright_red().bold(), msg.bright_red());
}

pub fn print_warning(msg: &str) {
    println!("  {} {}", "[⚠ INFO]".bright_yellow().bold(), msg.yellow());
}

pub fn print_info(msg: &str) {
    println!(
        "  {} {}",
        "[✦ INFO]".truecolor(96, 165, 250).bold(),
        msg.white()
    );
}

pub fn print_step(msg: &str) {
    println!("  {} {}", "▸".truecolor(167, 139, 250).bold(), msg.bright_white());
}

const BOX_INNER_WIDTH: usize = 72;

fn print_boxed_row(visible_len: usize, formatted_inner: &str) {
    let pad = BOX_INNER_WIDTH.saturating_sub(visible_len);
    println!(
        "{}{}{}{}",
        style_border("│"),
        formatted_inner,
        " ".repeat(pad),
        style_border("│")
    );
}

pub fn print_banner() {
    println!();
    println!(
        "{}",
        style_border("╭────────────────────────────────────────────────────────────────────────╮")
    );

    let title_plain = "  ✦ JINWOODESCRIPTIONS  •  RUST EDITION v2.0";
    let title_colored = format!(
        "  {}  {}",
        "✦ JINWOODESCRIPTIONS".truecolor(192, 132, 252).bold(),
        "•  RUST EDITION v2.0".truecolor(45, 212, 191).bold()
    );
    print_boxed_row(title_plain.chars().count(), &title_colored);

    let sub_plain = "  Automator Deskripsi Rilis Anime, Screenshot & Uploader";
    let sub_colored = format!(
        "  {}",
        "Automator Deskripsi Rilis Anime, Screenshot & Uploader".truecolor(203, 213, 225)
    );
    print_boxed_row(sub_plain.chars().count(), &sub_colored);

    println!(
        "{}",
        style_border("├────────────────────────────────────────────────────────────────────────┤")
    );

    let pills_plain = "  [Drag & Drop]  [OS Open/Save]  [7 Hosts]  [Auto Batch MKV]";
    let pills_colored = format!(
        "  {}  {}  {}  {}",
        "[Drag & Drop]".truecolor(147, 197, 253),
        "[OS Open/Save]".truecolor(45, 212, 191),
        "[7 Hosts]".bright_cyan(),
        "[Auto Batch MKV]".truecolor(192, 132, 252)
    );
    print_boxed_row(pills_plain.chars().count(), &pills_colored);

    println!(
        "{}",
        style_border("╰────────────────────────────────────────────────────────────────────────╯")
    );
}

pub fn print_main_menu() {
    println!();
    println!(
        "{}",
        style_border("╭─ PILIH SUMBER VIDEO ───────────────────────────────────────────────────╮")
    );

    #[cfg(windows)]
    let (open_desc, folder_desc) = (
        "Buka File Video (.mkv) via Windows Explorer",
        "Buka Multi-Folder Video (.mkv) via Windows Explorer",
    );
    #[cfg(not(windows))]
    let (open_desc, folder_desc) = (
        "Buka File Video (.mkv) via File Dialog Linux",
        "Buka Folder / Multi-Folder Video (.mkv) via Linux Dialog",
    );

    let rows: [(&str, &str, &str, bool); 4] = [
        ("[1]", "open  ", open_desc, false),
        ("[2]", "folder", folder_desc, false),
        ("[✦]", "drag  ", "Atau Drag & Drop file/folder langsung ke layar ini!", false),
        ("[0]", "keluar", "Tutup aplikasi JinwooDescriptions", true),
    ];

    for (badge, cmd, desc, is_exit) in rows {
        let plain = format!("  {badge}  {cmd}   {desc}");
        let formatted = if is_exit {
            format!(
                "  {}  {}   {}",
                badge.bright_red().bold(),
                cmd.bright_red(),
                desc.bright_white()
            )
        } else {
            let badge_c = if badge == "[✦]" {
                badge.truecolor(167, 139, 250).bold()
            } else {
                badge.truecolor(45, 212, 191).bold()
            };
            let cmd_c = if badge == "[✦]" {
                cmd.truecolor(147, 197, 253).bold()
            } else {
                cmd.bright_white().bold()
            };
            format!("  {badge_c}  {cmd_c}   {desc}")
        };
        print_boxed_row(plain.chars().count(), &formatted);
    }

    println!(
        "{}",
        style_border("╰────────────────────────────────────────────────────────────────────────╯")
    );
}

pub fn print_prompt(prompt: &str) {
    print!("{} ", prompt.truecolor(45, 212, 191).bold());
    let _ = io::stdout().flush();
}

pub fn print_sub_prompt(label: &str, hint: &str) {
    print!(
        "  {} {} {}: ",
        "❯".truecolor(167, 139, 250).bold(),
        label.bright_white().bold(),
        style_muted(hint)
    );
    let _ = io::stdout().flush();
}

pub fn print_video_header(idx: usize, total: usize, path: &Path) {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("Unknown");
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("VID")
        .to_uppercase();
    let size_mb = std::fs::metadata(path)
        .map(|m| m.len() as f64 / (1024.0 * 1024.0))
        .unwrap_or(0.0);

    println!();
    println!(
        "{}",
        style_border("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━")
    );
    println!(
        "  {} {} {}  {}",
        format!("[{idx}/{total}]").truecolor(192, 132, 252).bold(),
        format!("[{ext}]").black().on_truecolor(45, 212, 191).bold(),
        style_path(name),
        style_muted(&format!("({size_mb:.1} MB)"))
    );
    println!(
        "  {} {}",
        style_muted("Lokasi:"),
        style_muted(&path.display().to_string())
    );
    println!(
        "{}",
        style_border("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━")
    );
}

pub fn print_server_menu() {
    println!();
    println!(
        "  {} {}",
        "❯".truecolor(167, 139, 250).bold(),
        "Pilih Server Hosting Screenshot:".bright_white().bold()
    );
    let items = [
        ("1", "Catbox.moe", "[DEFAULT]", "Format stabil & aman untuk WA"),
        ("2", "FreeImage.host (iili.io)", "[CDN]", "Cloudflare CDN - Gratis & Anti-Limit"),
        ("3", "Lewd.pics", "[NO KEY]", "Gratis tanpa API key & stabil"),
        ("4", "Pomf2 (pomf2.lain.la)", "[FAST]", "Gratis & cepat dengan auto-retry"),
        ("5", "Sxcu.net", "[SG CDN]", "Cloudflare CDN Singapore - Gratis"),
        ("6", "x0.at", "[MINIMAL]", "Minimalis & cepat tanpa API key"),
        ("7", "ImgBB (imgbb.com)", "[API KEY]", "Permanen (memerlukan imgbb_key.txt)"),
    ];
    for (num, name, tag, desc) in items {
        println!(
            "     {} {:<26} {} {}",
            format!("[{num}]").truecolor(45, 212, 191).bold(),
            style_provider(name),
            format!("{:<10}", tag).truecolor(192, 132, 252),
            style_muted(desc)
        );
    }
    print!(
        "     {} {} ",
        "Pilihan".bright_white().bold(),
        style_muted("[1-7, Enter = Catbox.moe]:")
    );
    let _ = io::stdout().flush();
}

pub fn print_media_summary(meta: &MediaMetadata) {
    let total_secs = meta.duration_sec.max(0.0).round() as u64;
    let mins = (total_secs / 60) % 60;
    let hrs = total_secs / 3600;
    let secs = total_secs % 60;
    let dur_str = if hrs > 0 {
        format!("{hrs:02}:{mins:02}:{secs:02}")
    } else {
        format!("{mins:02}:{secs:02}")
    };

    let vid_info = meta
        .video
        .first()
        .map(|v| {
            format!(
                "{}x{} • {}",
                v.width,
                v.height,
                normalize_video_codec(&v.codec_name)
            )
        })
        .unwrap_or_else(|| "Tidak terdeteksi".to_string());

    println!();
    println!(
        "  {} {}",
        style_border("┌─"),
        style_accent("RINGKASAN MEDIA (FFPROBE)")
    );
    println!(
        "  {} {} {}   {} {}",
        style_border("│"),
        style_muted("Durasi:"),
        dur_str.bright_white().bold(),
        style_muted("Video:"),
        vid_info.truecolor(45, 212, 191).bold()
    );
    println!(
        "  {} {} {} audio   {} {} subtitle",
        style_border("│"),
        style_muted("Audio:"),
        meta.audio.len().to_string().bright_cyan().bold(),
        style_muted("• Subtitle:"),
        meta.subtitle.len().to_string().bright_cyan().bold()
    );
    println!("  {}", style_border("└──────────────────────────────────────"));
}

pub fn create_spinner(msg: &str) -> ProgressBar {
    let pb = ProgressBar::new_spinner();
    pb.set_style(
        ProgressStyle::with_template("  {spinner:.cyan.bold} {msg}")
            .unwrap_or_else(|_| ProgressStyle::default_spinner())
            .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
    );
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(std::time::Duration::from_millis(80));
    pb
}

pub fn create_progress_bar(len: u64, msg: &str) -> ProgressBar {
    let pb = ProgressBar::new(len);
    pb.set_style(
        ProgressStyle::with_template(
            "  {spinner:.cyan.bold} {msg} [{bar:24.cyan/blue}] {pos}/{len}",
        )
        .unwrap_or_else(|_| ProgressStyle::default_bar())
        .progress_chars("█▓░"),
    );
    pb.set_message(msg.to_string());
    pb.enable_steady_tick(std::time::Duration::from_millis(90));
    pb
}

pub fn print_upload_success(kind: &str, index: usize, total: usize, host: &str, url: &str) {
    println!(
        "     {} {} {:<10} │ {:<16} │ {}",
        "✓".bright_green().bold(),
        style_muted(&format!("[{index}/{total}]")),
        kind.bright_white(),
        style_provider(host),
        style_url(url)
    );
}

pub fn print_upload_error(kind: &str, index: usize, total: usize, err: &str) {
    println!(
        "     {} {} {:<10} │ {}",
        "✗".bright_red().bold(),
        style_muted(&format!("[{index}/{total}]")),
        kind.bright_white(),
        err.bright_red()
    );
}

pub fn print_fallback_warning(failed_host: &str, err: &str, next_host: &str) {
    println!(
        "     {} {} {} ({}). {} {}",
        "⚠".bright_yellow().bold(),
        style_provider(failed_host),
        "gagal".yellow(),
        style_muted(err),
        "Mengalihkan otomatis ke".yellow(),
        style_provider(next_host)
    );
}

pub fn print_auto_skip_notice(skipped_host: &str, reason: &str, next_host: &str) {
    println!(
        "     {} {} terkena gangguan global ({}). {} {}",
        "⚡".bright_yellow().bold(),
        style_provider(skipped_host),
        style_muted(reason),
        "Auto-skip di sesi ini, langsung gunakan".yellow(),
        style_provider(next_host)
    );
}

pub fn print_retry_warning(host: &str, attempt: u32, err: &str) {
    println!(
        "     {} {} percobaan {} gagal ({}). Mengulang 2 detik...",
        "⚠".bright_yellow().bold(),
        style_provider(host),
        attempt.to_string().bright_yellow().bold(),
        style_muted(err)
    );
}

pub fn print_rate_limit_wait(host: &str) {
    println!(
        "     {} {} terkena rate limit (429). Menunggu 2 detik...",
        "⏳".bright_yellow().bold(),
        style_provider(host)
    );
}

pub fn print_detected_batch(series_seasons: &BTreeMap<String, BTreeMap<u32, usize>>, total_files: usize) {
    println!();
    println!(
        "{}",
        style_border(&format!(
            "  ┌─ ANTREAN MKV TERDETEKSI ({total_files} File) ───────────────────────────────────────"
        ))
    );
    for (series, seasons) in series_seasons {
        println!(
            "  {}  {} {}",
            style_border("│"),
            "Seri:".bright_white().bold(),
            series.truecolor(45, 212, 191).bold()
        );
        for (season, count) in seasons {
            let season_label = if *season <= 1 {
                "Season 1 (tanpa suffix)".to_string()
            } else {
                format!("Season {season}")
            };
            println!(
                "  {}    {} {:<26} {} {} file",
                style_border("│"),
                "•".truecolor(167, 139, 250).bold(),
                season_label.bright_white(),
                "→".bright_black(),
                count.to_string().bright_cyan().bold()
            );
        }
    }
    println!(
        "{}",
        style_border("  └──────────────────────────────────────────────────────────────────────")
    );
}

pub fn print_when_done_menu() {
    println!();
    println!(
        "  {} {}",
        "❯".truecolor(167, 139, 250).bold(),
        "When Done (Aksi setelah seluruh antrean selesai):".bright_white().bold()
    );
    let items = [
        ("1", "Do nothing", "[DEFAULT]", "Kembali ke menu utama aplikasi"),
        ("2", "Shutdown", "[POWER]", "Matikan komputer setelah semua selesai"),
        ("3", "Sleep", "[POWER]", "Masuk mode tidur (Sleep / Suspend)"),
        ("4", "Hibernate", "[POWER]", "Simpan sesi ke disk (Hibernate)"),
        ("5", "Lock System", "[LOCK]", "Kunci layar komputer"),
        ("6", "Log off", "[USER]", "Keluar dari sesi pengguna saat ini"),
        ("7", "Quit JinwooDescriptions", "[EXIT]", "Tutup aplikasi otomatis setelah selesai"),
    ];
    for (num, name, tag, desc) in items {
        println!(
            "     {} {:<25} {} {}",
            format!("[{num}]").truecolor(45, 212, 191).bold(),
            name.bright_cyan().bold(),
            format!("{:<10}", tag).truecolor(192, 132, 252),
            style_muted(desc)
        );
    }
    print!(
        "     {} {} ",
        "Pilihan".bright_white().bold(),
        style_muted("[1-7, Enter = Do nothing]:")
    );
    let _ = io::stdout().flush();
}

pub fn print_completion_card(
    saved_md: &Path,
    full_ok: usize,
    thumb_ok: usize,
    total_shots: usize,
) {
    println!();
    println!(
        "{}",
        style_border("  ┌─ FILE SELESAI ────────────────────────────────────────────────────────")
    );
    println!(
        "  {}  {} {}/{} Full-Res  •  {}/{} Thumbnail",
        style_border("│"),
        "Screenshot:".bright_white().bold(),
        full_ok.to_string().bright_green().bold(),
        total_shots,
        thumb_ok.to_string().bright_green().bold(),
        total_shots
    );
    println!(
        "  {}  {} {}",
        style_border("│"),
        "Disimpan  :".bright_white().bold(),
        style_path(&saved_md.display().to_string())
    );
    println!(
        "{}",
        style_border("  └──────────────────────────────────────────────────────────────────────")
    );
}

pub fn print_batch_summary(
    ok_count: usize,
    total_count: usize,
    output_dir: &Path,
    failed_items: &[(PathBuf, String)],
    when_done: WhenDoneAction,
) {
    println!();
    println!(
        "{}",
        style_border("╭─ RINGKASAN EKSEKUSI BATCH ─────────────────────────────────────────────╮")
    );
    println!(
        "{}  {} {}/{} file berhasil diproses",
        style_border("│"),
        "Status    :".bright_white().bold(),
        ok_count.to_string().bright_green().bold(),
        total_count
    );
    if !failed_items.is_empty() {
        println!(
            "{}  {} {} file gagal",
            style_border("│"),
            "Gagal     :".bright_white().bold(),
            failed_items.len().to_string().bright_red().bold()
        );
        for (path, err) in failed_items {
            let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("file");
            println!(
                "{}    {} {} ({})",
                style_border("│"),
                "✗".bright_red().bold(),
                fname.bright_white(),
                err.bright_red()
            );
        }
    }
    println!(
        "{}  {} {}",
        style_border("│"),
        "Folder Out:".bright_white().bold(),
        style_path(&output_dir.display().to_string())
    );
    println!(
        "{}  {} {}",
        style_border("│"),
        "When Done :".bright_white().bold(),
        when_done.display_name().bright_cyan().bold()
    );
    println!(
        "{}",
        style_border("╰────────────────────────────────────────────────────────────────────────╯")
    );
}
