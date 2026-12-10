use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context, Result};
use rand::Rng;
use reqwest::blocking::{multipart, Client};
use reqwest::header::{HeaderMap, LOCATION, SET_COOKIE};
use reqwest::redirect::Policy;
use serde::Deserialize;

use crate::parser::{find_bundled_file, resolve_tool_binary};
use crate::ui;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64)";
const FREEIMAGE_PUBLIC_KEY: &str = "6d207e02198a847aa98d0a2a901485a5";

/// Direktori sementara yang otomatis dibersihkan saat keluar dari cakupan.
pub struct TempShotDir {
    pub path: PathBuf,
}

impl TempShotDir {
    pub fn create() -> Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let dir = env::temp_dir().join(format!("jinwoodescription_shots_{nanos}"));
        fs::create_dir_all(&dir)
            .with_context(|| format!("gagal membuat folder sementara: {}", dir.display()))?;
        Ok(Self { path: dir })
    }
}

impl Drop for TempShotDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageProvider {
    Catbox,
    FreeImage,
    LewdPics,
    Pomf2,
    Sxcu,
    X0,
    ImgBB,
}

impl ImageProvider {
    pub fn from_choice(choice: &str) -> Self {
        match choice.trim().to_lowercase().as_str() {
            "2" | "freeimage" | "iili" => Self::FreeImage,
            "3" | "lewd" | "lewdpics" => Self::LewdPics,
            "4" | "pomf" | "pomf2" => Self::Pomf2,
            "5" | "sxcu" => Self::Sxcu,
            "6" | "x0" | "x0at" => Self::X0,
            "7" | "imgbb" => Self::ImgBB,
            _ => Self::Catbox,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Catbox => "Catbox.moe",
            Self::FreeImage => "FreeImage.host (iili.io)",
            Self::LewdPics => "Lewd.pics",
            Self::Pomf2 => "Pomf2 (pomf2.lain.la)",
            Self::Sxcu => "Sxcu.net",
            Self::X0 => "x0.at",
            Self::ImgBB => "ImgBB (imgbb.com)",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Catbox => "Catbox.moe",
            Self::FreeImage => "FreeImage.host",
            Self::LewdPics => "Lewd.pics",
            Self::Pomf2 => "Pomf2",
            Self::Sxcu => "Sxcu.net",
            Self::X0 => "x0.at",
            Self::ImgBB => "ImgBB",
        }
    }

    pub fn fallback_chain(self) -> Vec<ImageProvider> {
        match self {
            Self::FreeImage => vec![
                Self::FreeImage,
                Self::LewdPics,
                Self::Catbox,
                Self::Pomf2,
                Self::Sxcu,
                Self::X0,
            ],
            Self::LewdPics => vec![
                Self::LewdPics,
                Self::FreeImage,
                Self::Catbox,
                Self::Pomf2,
                Self::Sxcu,
                Self::X0,
            ],
            Self::Pomf2 => vec![
                Self::Pomf2,
                Self::FreeImage,
                Self::LewdPics,
                Self::Sxcu,
                Self::Catbox,
                Self::X0,
            ],
            Self::Sxcu => vec![
                Self::Sxcu,
                Self::FreeImage,
                Self::LewdPics,
                Self::Pomf2,
                Self::Catbox,
                Self::X0,
            ],
            Self::X0 => vec![
                Self::X0,
                Self::FreeImage,
                Self::LewdPics,
                Self::Catbox,
                Self::Pomf2,
                Self::Sxcu,
            ],
            Self::ImgBB => vec![
                Self::ImgBB,
                Self::FreeImage,
                Self::LewdPics,
                Self::Catbox,
                Self::Pomf2,
                Self::Sxcu,
            ],
            Self::Catbox => vec![
                Self::Catbox,
                Self::FreeImage,
                Self::LewdPics,
                Self::Pomf2,
                Self::Sxcu,
                Self::X0,
            ],
        }
    }
}

/// Mengambil N pasang screenshot (Full-Res + Thumbnail 500px) dari segmen aman 35%-65% durasi video.
pub fn take_screenshots<F>(
    file_path: &Path,
    duration_sec: f64,
    count: usize,
    mut on_progress: F,
) -> Result<(TempShotDir, Vec<(PathBuf, PathBuf)>)>
where
    F: FnMut(usize, usize),
{
    let temp_dir = TempShotDir::create()?;
    let ffmpeg_bin = resolve_tool_binary("ffmpeg");
    let file_arg = file_path
        .to_str()
        .ok_or_else(|| anyhow!("path video tidak valid untuk ffmpeg"))?;

    let mut rng = rand::thread_rng();
    let mut pairs = Vec::with_capacity(count);

    let (safe_start, interval) = if duration_sec > 2.0 {
        let start = duration_sec * 0.35;
        let end = duration_sec * 0.65;
        (start, (end - start) / count as f64)
    } else {
        (0.0, (duration_sec.max(0.1)) / count.max(1) as f64)
    };

    for i in 0..count {
        let base_time = safe_start + (interval * i as f64) + (interval / 2.0);
        let wiggle = (rng.gen::<f64>() - 0.5) * (interval * 0.4);
        let final_time = (base_time + wiggle).max(0.0);
        let time_str = format!("{final_time:.3}");

        let out_path = temp_dir.path.join(format!("thumb_{i}_full.jpg"));
        let thumb_path = temp_dir.path.join(format!("thumb_{i}_small.jpg"));

        let out_str = out_path.to_string_lossy().to_string();
        let thumb_str = thumb_path.to_string_lossy().to_string();

        let full_res = Command::new(&ffmpeg_bin)
            .args([
                "-y", "-ss", &time_str, "-i", file_arg, "-vframes", "1", "-q:v", "2", &out_str,
            ])
            .output()
            .with_context(|| {
                format!(
                    "gagal menjalankan ffmpeg ({}) — pastikan ffmpeg.exe tersedia",
                    ffmpeg_bin.display()
                )
            })?;

        if !full_res.status.success() {
            let err_txt = String::from_utf8_lossy(&full_res.stderr);
            return Err(anyhow!("gagal ambil screenshot full: {}", err_txt.trim()));
        }

        let thumb_res = Command::new(&ffmpeg_bin)
            .args([
                "-y",
                "-i",
                &out_str,
                "-vf",
                "scale=500:-1",
                "-q:v",
                "2",
                &thumb_str,
            ])
            .output()
            .context("gagal menjalankan ffmpeg untuk thumbnail")?;

        if !thumb_res.status.success() {
            let err_txt = String::from_utf8_lossy(&thumb_res.stderr);
            return Err(anyhow!("gagal buat thumbnail: {}", err_txt.trim()));
        }

        pairs.push((out_path, thumb_path));
        on_progress(i + 1, count);
    }

    Ok((temp_dir, pairs))
}

/// Status sesi upload untuk auto-skip sementara server yang mengalami gangguan global.
#[derive(Debug, Clone, Default)]
pub struct UploadSession {
    skipped_providers: Vec<ImageProvider>,
}

impl UploadSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_skipped(&self, provider: ImageProvider) -> bool {
        self.skipped_providers.contains(&provider)
    }

    pub fn mark_skipped(&mut self, provider: ImageProvider) {
        if !self.is_skipped(provider) {
            self.skipped_providers.push(provider);
        }
    }

    /// Mengembalikan daftar server dari rantai fallback yang belum di-skip pada sesi ini.
    /// Jika seluruh server sempat di-skip, kembalikan rantai penuh agar tidak buntu.
    pub fn active_chain(&self, preferred: ImageProvider) -> Vec<ImageProvider> {
        let full = preferred.fallback_chain();
        let active: Vec<ImageProvider> = full
            .iter()
            .copied()
            .filter(|srv| !self.is_skipped(*srv))
            .collect();
        if active.is_empty() {
            full
        } else {
            active
        }
    }

    /// Server aktif pertama yang akan dipakai untuk upload berikutnya di sesi ini.
    pub fn effective_provider(&self, preferred: ImageProvider) -> ImageProvider {
        self.active_chain(preferred)
            .into_iter()
            .next()
            .unwrap_or(preferred)
    }

    fn reset_if_exhausted(&mut self, preferred: ImageProvider) {
        let full = preferred.fallback_chain();
        if !full.is_empty() && full.iter().all(|p| self.is_skipped(*p)) {
            self.skipped_providers.clear();
        }
    }
}

/// Menilai apakah pesan error menunjukkan gangguan global/persisten sehingga server
/// sebaiknya di-skip untuk sisa unggahan pada sesi yang sama.
pub fn is_global_provider_error(err_msg: &str) -> bool {
    let lower = err_msg.to_ascii_lowercase();
    let patterns = [
        "\"code\":111",
        "code: 111",
        "internal upload error",
        "\"code\":130",
        "code: 130",
        "daily upload limit",
        "rate limit",
        "too many requests",
        "http 429",
        "http 500",
        "http 502",
        "http 503",
        "http 504",
        "http 401",
        "http 403",
        "api key imgbb belum diisi",
        "error sending request",
        "connection refused",
        "dns error",
        "timed out",
    ];
    patterns.iter().any(|p| lower.contains(p))
}

fn is_freeimage_auth_error(err_msg: &str) -> bool {
    let lower = err_msg.to_ascii_lowercase();
    let patterns = [
        "http 401",
        "http 403",
        "auth_token",
        "invalid content owner",
        "unauthorized",
        "forbidden",
        "login",
        "session",
    ];
    patterns.iter().any(|p| lower.contains(p))
}

/// Mengunggah gambar ke server pilihan dengan mekanisme auto-fallback dan auto-skip sesi.
#[allow(dead_code)]
pub fn upload_by_server(file_path: &Path, provider: ImageProvider) -> Result<(String, &'static str)> {
    let mut session = UploadSession::new();
    upload_by_server_with_session(file_path, provider, &mut session)
}

/// Mengunggah gambar dengan melacak server yang terkena error global dalam satu sesi.
pub fn upload_by_server_with_session(
    file_path: &Path,
    provider: ImageProvider,
    session: &mut UploadSession,
) -> Result<(String, &'static str)> {
    session.reset_if_exhausted(provider);
    let chain = session.active_chain(provider);
    let mut last_err = anyhow!("tidak ada server tersedia");

    for (idx, srv) in chain.iter().copied().enumerate() {
        let name = srv.short_name();
        let res = match srv {
            ImageProvider::FreeImage => upload_to_freeimage_host(file_path),
            ImageProvider::LewdPics => upload_to_lewd_pics(file_path),
            ImageProvider::X0 => upload_to_x0(file_path),
            ImageProvider::Pomf2 => upload_to_pomf2(file_path),
            ImageProvider::Sxcu => upload_to_sxcu(file_path),
            ImageProvider::ImgBB => match get_imgbb_key() {
                Some(key) => upload_to_imgbb(file_path, &key),
                None => Err(anyhow!("API key ImgBB belum diisi di imgbb_key.txt")),
            },
            ImageProvider::Catbox => upload_to_catbox(file_path),
        };

        match res {
            Ok(url) if !url.is_empty() => return Ok((url, name)),
            Ok(_) => last_err = anyhow!("respons URL kosong dari {name}"),
            Err(e) => last_err = e,
        }

        let err_str = last_err.to_string();
        let global_err = is_global_provider_error(&err_str);
        if global_err {
            session.mark_skipped(srv);
        }

        if idx + 1 < chain.len() {
            let next_name = chain[idx + 1].display_name();
            if global_err {
                ui::print_auto_skip_notice(name, &err_str, next_name);
            } else {
                ui::print_fallback_warning(name, &err_str, next_name);
            }
            thread::sleep(Duration::from_secs(1));
        }
    }

    Err(anyhow!("semua server upload gagal: {last_err}"))
}

fn build_file_part(file_path: &Path) -> Result<multipart::Part> {
    let bytes = fs::read(file_path)
        .with_context(|| format!("gagal membaca file gambar: {}", file_path.display()))?;
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("screenshot.jpg")
        .to_string();
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let mime = match ext.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "webp" => "image/webp",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    };
    multipart::Part::bytes(bytes)
        .file_name(file_name)
        .mime_str(mime)
        .context("gagal mengatur MIME type file gambar")
}

fn http_client(timeout_secs: u64) -> Result<Client> {
    Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .context("gagal membuat HTTP client")
}

fn upload_to_catbox(file_path: &Path) -> Result<String> {
    let mut last_err = anyhow!("gagal upload ke Catbox");
    for attempt in 1..=3 {
        match do_upload_catbox(file_path) {
            Ok(url) if !url.is_empty() => return Ok(url),
            Ok(_) => last_err = anyhow!("respons URL kosong"),
            Err(e) => last_err = e,
        }
        if attempt < 3 {
            ui::print_retry_warning("Catbox.moe", attempt, &last_err.to_string());
            thread::sleep(Duration::from_secs(2));
        }
    }
    Err(anyhow!(
        "gagal upload ke Catbox setelah 3 percobaan: {last_err}"
    ))
}

fn do_upload_catbox(file_path: &Path) -> Result<String> {
    let part = build_file_part(file_path)?;
    let form = multipart::Form::new()
        .text("reqtype", "fileupload")
        .part("fileToUpload", part);

    let resp = http_client(30)?
        .post("https://catbox.moe/user/api.php")
        .header("User-Agent", USER_AGENT)
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let trimmed = text.trim().to_string();
    if !trimmed.starts_with("http") {
        return Err(anyhow!("respons tidak valid: {trimmed}"));
    }
    Ok(trimmed)
}

#[derive(Deserialize)]
struct PomfFile {
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct PomfResponse {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    files: Vec<PomfFile>,
}

fn upload_to_pomf2(file_path: &Path) -> Result<String> {
    let mut last_err = anyhow!("gagal upload ke Pomf2");
    for attempt in 1..=2 {
        match do_upload_pomf2(file_path) {
            Ok(url) if !url.is_empty() => return Ok(url),
            Ok(_) => last_err = anyhow!("respons URL kosong"),
            Err(e) => last_err = e,
        }
        if last_err.to_string().contains("429") && attempt < 2 {
            ui::print_rate_limit_wait("Pomf2");
            thread::sleep(Duration::from_secs(2));
            continue;
        }
        break;
    }
    Err(last_err)
}

fn do_upload_pomf2(file_path: &Path) -> Result<String> {
    let part = build_file_part(file_path)?;
    let form = multipart::Form::new().part("files[]", part);

    let resp = http_client(20)?
        .post("https://pomf2.lain.la/upload.php")
        .header("User-Agent", USER_AGENT)
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let res: PomfResponse = serde_json::from_str(&text)?;
    let url = res
        .files
        .first()
        .map(|f| f.url.trim().to_string())
        .unwrap_or_default();

    if !res.success || url.is_empty() {
        return Err(anyhow!("upload Pomf2 gagal: {text}"));
    }
    Ok(url)
}

#[derive(Deserialize)]
struct SxcuResponse {
    #[serde(default)]
    id: String,
}

fn upload_to_sxcu(file_path: &Path) -> Result<String> {
    let mut last_err = anyhow!("gagal upload ke Sxcu.net");
    for attempt in 1..=2 {
        match do_upload_sxcu(file_path) {
            Ok(url) if !url.is_empty() => return Ok(url),
            Ok(_) => last_err = anyhow!("respons URL kosong"),
            Err(e) => last_err = e,
        }
        if last_err.to_string().contains("429") && attempt < 2 {
            ui::print_rate_limit_wait("Sxcu.net");
            thread::sleep(Duration::from_secs(2));
            continue;
        }
        break;
    }
    Err(last_err)
}

fn do_upload_sxcu(file_path: &Path) -> Result<String> {
    let part = build_file_part(file_path)?;
    let form = multipart::Form::new().part("file", part);

    let resp = http_client(20)?
        .post("https://sxcu.net/api/files/create")
        .header("User-Agent", USER_AGENT)
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let res: SxcuResponse = serde_json::from_str(&text)?;
    if res.id.is_empty() {
        return Err(anyhow!("upload sxcu gagal: {text}"));
    }
    Ok(format!("https://sxcu.net/{}.jpeg", res.id))
}

#[derive(Default, Deserialize)]
struct ImgbbData {
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct ImgbbResponse {
    #[serde(default)]
    data: ImgbbData,
    #[serde(default)]
    success: bool,
}

fn upload_to_imgbb(file_path: &Path, api_key: &str) -> Result<String> {
    let part = build_file_part(file_path)?;
    let form = multipart::Form::new().part("image", part);
    let req_url = format!("https://api.imgbb.com/1/upload?key={api_key}");

    let resp = http_client(20)?
        .post(&req_url)
        .header("User-Agent", USER_AGENT)
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let res: ImgbbResponse = serde_json::from_str(&text)?;
    if !res.success || res.data.url.is_empty() {
        return Err(anyhow!("upload ImgBB gagal: {text}"));
    }
    Ok(res.data.url)
}

pub fn get_imgbb_key() -> Option<String> {
    if let Some(key_file) = find_bundled_file("imgbb_key.txt") {
        if let Ok(content) = fs::read_to_string(key_file) {
            for line in content.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    env::var("IMGBB_API_KEY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[derive(Deserialize)]
struct FreeImageImage {
    #[serde(default)]
    url: String,
}

#[derive(Deserialize)]
struct FreeImageError {
    #[serde(default)]
    message: String,
}

#[derive(Deserialize)]
struct FreeImageResponse {
    #[serde(default)]
    status_code: i32,
    #[serde(default)]
    image: Option<FreeImageImage>,
    #[serde(default)]
    error: Option<FreeImageError>,
}

#[derive(Debug, Clone)]
struct FreeImageCredentials {
    username: String,
    password: String,
    cookie: Option<String>,
    auth_token: Option<String>,
}

#[derive(Debug, Clone)]
struct FreeImageSession {
    cookie_header: String,
    auth_token: String,
}

static FREEIMAGE_SESSION: OnceLock<Mutex<Option<FreeImageSession>>> = OnceLock::new();

fn session_cache() -> &'static Mutex<Option<FreeImageSession>> {
    FREEIMAGE_SESSION.get_or_init(|| Mutex::new(None))
}

fn parse_freeimage_credentials(content: &str) -> Option<FreeImageCredentials> {
    let mut username = String::new();
    let mut password = String::new();
    let mut cookie = None;
    let mut auth_token = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
            if val.is_empty() {
                continue;
            }
            match key.as_str() {
                "username" | "email" | "login" | "user" => username = val,
                "password" | "pass" => password = val,
                "cookie" | "cookies" => cookie = Some(val),
                "auth_token" | "token" => auth_token = Some(val),
                _ => {}
            }
        }
    }

    if (!username.is_empty() && !password.is_empty()) || (cookie.is_some() && auth_token.is_some()) {
        Some(FreeImageCredentials {
            username,
            password,
            cookie,
            auth_token,
        })
    } else {
        None
    }
}

fn load_freeimage_credentials() -> Option<FreeImageCredentials> {
    let env_cookie = env::var("FREEIMAGE_COOKIE")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let env_token = env::var("FREEIMAGE_AUTH_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if env_cookie.is_some() && env_token.is_some() {
        return Some(FreeImageCredentials {
            username: String::new(),
            password: String::new(),
            cookie: env_cookie,
            auth_token: env_token,
        });
    }

    let env_user = env::var("FREEIMAGE_USERNAME")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let env_pass = env::var("FREEIMAGE_PASSWORD")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let (Some(u), Some(p)) = (env_user, env_pass) {
        return Some(FreeImageCredentials {
            username: u,
            password: p,
            cookie: None,
            auth_token: None,
        });
    }

    if let Some(cfg_path) = find_bundled_file("freeimage_account.txt") {
        if let Ok(content) = fs::read_to_string(cfg_path) {
            return parse_freeimage_credentials(&content);
        }
    }

    None
}

fn collect_set_cookies(headers: &HeaderMap, jar: &mut BTreeMap<String, String>) {
    for val in headers.get_all(SET_COOKIE) {
        if let Ok(raw) = val.to_str() {
            let first_part = raw.split(';').next().unwrap_or("").trim();
            if let Some((name, value)) = first_part.split_once('=') {
                let k = name.trim();
                let v = value.trim();
                if !k.is_empty() && v != "deleted" {
                    jar.insert(k.to_string(), v.to_string());
                }
            }
        }
    }
}

fn format_cookie_header(jar: &BTreeMap<String, String>) -> String {
    jar.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn extract_auth_token(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(pos) = rest.find("auth_token") {
        let after = &rest[pos + "auth_token".len()..];
        let trimmed = after.trim_start();

        // Pola JS: auth_token = "abcd..." atau 'abcd...'
        if let Some(eq_rest) = trimmed.strip_prefix('=') {
            let val_part = eq_rest.trim_start();
            if let Some(quote) = val_part.chars().next().filter(|c| *c == '"' || *c == '\'') {
                if let Some(end) = val_part[1..].find(quote) {
                    let candidate = &val_part[1..1 + end];
                    if candidate.len() >= 16 && candidate.chars().all(|c| c.is_ascii_alphanumeric()) {
                        return Some(candidate.to_string());
                    }
                }
            }
        }

        // Pola input hidden HTML: name="auth_token" ... value="abcd..."
        let snippet = &after[..after.len().min(120)];
        if let Some(vpos) = snippet.find("value=") {
            let val_part = snippet[vpos + "value=".len()..].trim_start();
            if let Some(quote) = val_part.chars().next().filter(|c| *c == '"' || *c == '\'') {
                if let Some(end) = val_part[1..].find(quote) {
                    let candidate = &val_part[1..1 + end];
                    if candidate.len() >= 16 && candidate.chars().all(|c| c.is_ascii_alphanumeric()) {
                        return Some(candidate.to_string());
                    }
                }
            }
        }

        rest = after;
    }
    None
}

fn login_freeimage_host(creds: &FreeImageCredentials) -> Result<FreeImageSession> {
    if let (Some(cookie), Some(token)) = (&creds.cookie, &creds.auth_token) {
        return Ok(FreeImageSession {
            cookie_header: cookie.clone(),
            auth_token: token.clone(),
        });
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(25))
        .redirect(Policy::none())
        .build()
        .context("gagal membuat HTTP client login FreeImage.host")?;

    let mut jar: BTreeMap<String, String> = BTreeMap::new();

    let login_page = client
        .get("https://freeimage.host/login")
        .header("User-Agent", USER_AGENT)
        .send()
        .context("gagal membuka halaman login FreeImage.host")?;
    collect_set_cookies(login_page.headers(), &mut jar);
    let login_html = login_page.text().unwrap_or_default();
    let initial_token = extract_auth_token(&login_html)
        .ok_or_else(|| anyhow!("gagal menemukan auth_token di halaman login FreeImage.host"))?;

    let post_resp = client
        .post("https://freeimage.host/login")
        .header("User-Agent", USER_AGENT)
        .header("Cookie", format_cookie_header(&jar))
        .header("Referer", "https://freeimage.host/login")
        .header("Origin", "https://freeimage.host")
        .form(&[
            ("login-subject", creds.username.as_str()),
            ("password", creds.password.as_str()),
            ("auth_token", initial_token.as_str()),
            ("keep-login", "1"),
        ])
        .send()
        .context("gagal mengirim login ke FreeImage.host")?;

    collect_set_cookies(post_resp.headers(), &mut jar);

    let post_html = if post_resp.status().is_redirection() {
        let loc = post_resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("/");
        let next_url = if loc.starts_with("http") {
            loc.to_string()
        } else if loc.starts_with('/') {
            format!("https://freeimage.host{loc}")
        } else {
            format!("https://freeimage.host/{loc}")
        };

        let next_resp = client
            .get(&next_url)
            .header("User-Agent", USER_AGENT)
            .header("Cookie", format_cookie_header(&jar))
            .send()
            .context("gagal mengikuti redirect setelah login FreeImage.host")?;
        collect_set_cookies(next_resp.headers(), &mut jar);
        next_resp.text().unwrap_or_default()
    } else {
        post_resp.text().unwrap_or_default()
    };

    if !jar.contains_key("KEEP_LOGIN") && post_html.contains("name=\"login-subject\"") {
        return Err(anyhow!(
            "login FreeImage.host gagal (cek username/password di freeimage_account.txt)"
        ));
    }

    let final_token = if let Some(tok) = extract_auth_token(&post_html) {
        tok
    } else {
        let home = client
            .get("https://freeimage.host/")
            .header("User-Agent", USER_AGENT)
            .header("Cookie", format_cookie_header(&jar))
            .send()
            .context("gagal memuat halaman utama FreeImage.host untuk auth_token")?;
        collect_set_cookies(home.headers(), &mut jar);
        let home_html = home.text().unwrap_or_default();
        extract_auth_token(&home_html)
            .ok_or_else(|| anyhow!("auth_token sesi FreeImage.host tidak ditemukan"))?
    };

    Ok(FreeImageSession {
        cookie_header: format_cookie_header(&jar),
        auth_token: final_token,
    })
}

fn upload_via_freeimage_session(file_path: &Path, session: &FreeImageSession) -> Result<String> {
    let part = build_file_part(file_path)?;
    let ts_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .to_string();

    let form = multipart::Form::new()
        .part("source", part)
        .text("type", "file")
        .text("action", "upload")
        .text("timestamp", ts_ms)
        .text("auth_token", session.auth_token.clone());

    let resp = http_client(30)?
        .post("https://freeimage.host/json")
        .header("User-Agent", USER_AGENT)
        .header("Cookie", &session.cookie_header)
        .header("Origin", "https://freeimage.host")
        .header("Referer", "https://freeimage.host/")
        .header("X-Requested-With", "XMLHttpRequest")
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let res: FreeImageResponse = serde_json::from_str(&text)
        .with_context(|| format!("respons JSON FreeImage tidak valid: {text}"))?;
    let url = res.image.map(|i| i.url).unwrap_or_default();
    if res.status_code != 200 || url.is_empty() {
        let msg = res
            .error
            .map(|e| e.message)
            .filter(|m| !m.is_empty())
            .unwrap_or(text);
        return Err(anyhow!("upload FreeImage gagal: {msg}"));
    }
    Ok(url)
}

fn upload_to_freeimage_public_api(file_path: &Path) -> Result<String> {
    let part = build_file_part(file_path)?;
    let form = multipart::Form::new()
        .text("key", FREEIMAGE_PUBLIC_KEY)
        .text("action", "upload")
        .text("format", "json")
        .part("source", part);

    let resp = http_client(30)?
        .post("https://freeimage.host/api/1/upload")
        .header("User-Agent", USER_AGENT)
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let res: FreeImageResponse = serde_json::from_str(&text)?;
    let url = res.image.map(|i| i.url).unwrap_or_default();
    if res.status_code != 200 || url.is_empty() {
        let msg = res
            .error
            .map(|e| e.message)
            .filter(|m| !m.is_empty())
            .unwrap_or(text);
        return Err(anyhow!("upload FreeImage gagal: {msg}"));
    }
    Ok(url)
}

fn upload_to_freeimage_host(file_path: &Path) -> Result<String> {
    if let Some(creds) = load_freeimage_credentials() {
        let cached = {
            let guard = session_cache().lock().unwrap_or_else(|e| e.into_inner());
            guard.clone()
        };

        let session = match cached {
            Some(s) => s,
            None => {
                let fresh = login_freeimage_host(&creds)?;
                let mut guard = session_cache().lock().unwrap_or_else(|e| e.into_inner());
                *guard = Some(fresh.clone());
                fresh
            }
        };

        match upload_via_freeimage_session(file_path, &session) {
            Ok(url) => return Ok(url),
            Err(first_err) => {
                // Hanya login ulang jika error menunjukkan sesi/token kadaluarsa, bukan error global server.
                if creds.cookie.is_none()
                    && !creds.username.is_empty()
                    && is_freeimage_auth_error(&first_err.to_string())
                {
                    if let Ok(fresh) = login_freeimage_host(&creds) {
                        {
                            let mut guard = session_cache().lock().unwrap_or_else(|e| e.into_inner());
                            *guard = Some(fresh.clone());
                        }
                        if let Ok(url) = upload_via_freeimage_session(file_path, &fresh) {
                            return Ok(url);
                        }
                    }
                }
                return Err(first_err);
            }
        }
    }

    upload_to_freeimage_public_api(file_path)
}

fn upload_to_lewd_pics(file_path: &Path) -> Result<String> {
    let part = build_file_part(file_path)?;
    let form = multipart::Form::new()
        .text("curl2", "1")
        .part("fileToUpload", part);

    let resp = http_client(30)?
        .post("https://lewd.pics/p/")
        .header("User-Agent", USER_AGENT)
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let raw = text.trim();
    if !raw.starts_with("http") {
        return Err(anyhow!("respons tidak valid: {raw}"));
    }
    Ok(raw.replacen("?i=", "", 1))
}

fn upload_to_x0(file_path: &Path) -> Result<String> {
    let part = build_file_part(file_path)?;
    let form = multipart::Form::new().part("file", part);

    let resp = http_client(30)?
        .post("https://x0.at/")
        .header("User-Agent", USER_AGENT)
        .multipart(form)
        .send()?;

    let status = resp.status();
    let text = resp.text().unwrap_or_default();
    if !status.is_success() {
        return Err(anyhow!("HTTP {}: {}", status.as_u16(), text));
    }

    let raw = text.trim().to_string();
    if !raw.starts_with("http") {
        return Err(anyhow!("respons tidak valid: {raw}"));
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_provider_choice_and_fallback() {
        assert_eq!(ImageProvider::from_choice(""), ImageProvider::Catbox);
        assert_eq!(ImageProvider::from_choice("2"), ImageProvider::FreeImage);
        assert_eq!(ImageProvider::from_choice("sxcu"), ImageProvider::Sxcu);
        let chain = ImageProvider::Pomf2.fallback_chain();
        assert_eq!(chain[0], ImageProvider::Pomf2);
        assert!(chain.contains(&ImageProvider::Catbox));
    }

    #[test]
    fn test_take_screenshots_and_temp_cleanup_when_available() {
        let ffmpeg = resolve_tool_binary("ffmpeg");
        let sample = Path::new("../Go_Version/File Hasil Encode Mp4/JinwooStream-KATOSS_S2-07-1080p-DubJP-SubID.mp4");
        let has_ffmpeg = ffmpeg.is_file()
            || Command::new(&ffmpeg)
                .arg("-version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
        if sample.is_file() && has_ffmpeg {
            let temp_path_copy;
            {
                let (guard, pairs) = take_screenshots(sample, 120.0, 1, |_, _| {})
                    .expect("ffmpeg screenshot should succeed");
                assert_eq!(pairs.len(), 1);
                assert!(pairs[0].0.is_file());
                assert!(pairs[0].1.is_file());
                temp_path_copy = guard.path.clone();
            }
            assert!(!temp_path_copy.exists(), "temp dir should be cleaned up on drop");
        }
    }

    #[test]
    fn test_freeimage_auth_token_and_cookie_parsing() {
        let html = r#"<script>PF.obj.config.auth_token = "b59e47936ef8ebc673c845aaa45100ddf57e19ec";</script>"#;
        assert_eq!(
            extract_auth_token(html).as_deref(),
            Some("b59e47936ef8ebc673c845aaa45100ddf57e19ec")
        );

        let hidden = r#"<input type="hidden" name="auth_token" value="d2b27953bc0653b82f4ac45632fa57e1f02f506f">"#;
        assert_eq!(
            extract_auth_token(hidden).as_deref(),
            Some("d2b27953bc0653b82f4ac45632fa57e1f02f506f")
        );

        let mut jar = BTreeMap::new();
        let mut headers = HeaderMap::new();
        headers.append(SET_COOKIE, "PHPSESSID=abc123; path=/; HttpOnly".parse().unwrap());
        headers.append(SET_COOKIE, "KEEP_LOGIN=xyz789; path=/".parse().unwrap());
        collect_set_cookies(&headers, &mut jar);
        assert_eq!(format_cookie_header(&jar), "KEEP_LOGIN=xyz789; PHPSESSID=abc123");

        let creds = parse_freeimage_credentials("# comment\nusername=jinwoostream\npassword=secret\n")
            .expect("should parse credentials");
        assert_eq!(creds.username, "jinwoostream");
        assert_eq!(creds.password, "secret");
    }

    #[test]
    fn test_upload_session_auto_skip_on_global_error() {
        assert!(is_global_provider_error(
            r#"HTTP 400: {"status_code":400,"error":{"message":"Internal upload error","code":111},"status_txt":"Bad Request"}"#
        ));
        assert!(is_global_provider_error("You have reached the daily upload limit"));
        assert!(is_global_provider_error("HTTP 429: Rate limit exceeded"));
        assert!(!is_global_provider_error("respons tidak valid: temporary glitch"));

        assert!(!is_freeimage_auth_error(
            r#"HTTP 400: {"status_code":400,"error":{"message":"Internal upload error","code":111}}"#
        ));
        assert!(is_freeimage_auth_error("Invalid content owner request"));
        assert!(is_freeimage_auth_error("HTTP 403: Forbidden"));

        let mut session = UploadSession::new();
        assert_eq!(
            session.effective_provider(ImageProvider::FreeImage),
            ImageProvider::FreeImage
        );
        session.mark_skipped(ImageProvider::FreeImage);
        assert_eq!(
            session.effective_provider(ImageProvider::FreeImage),
            ImageProvider::LewdPics
        );
        let chain = session.active_chain(ImageProvider::FreeImage);
        assert_eq!(chain[0], ImageProvider::LewdPics);
        assert!(!chain.contains(&ImageProvider::FreeImage));
    }

    #[test]
    #[ignore]
    fn test_live_session_auto_skip_freeimage_to_lewd() {
        let ping = Path::new("../Go_Version/test_ping.jpg");
        assert!(ping.is_file());
        let mut session = UploadSession::new();
        let (url1, host1) =
            upload_by_server_with_session(ping, ImageProvider::FreeImage, &mut session)
                .expect("1st upload should succeed via fallback");
        println!("Shot 1 => ({host1}) {url1}");
        let next_expected = session.effective_provider(ImageProvider::FreeImage);
        println!("Effective provider for Shot 2 => {}", next_expected.display_name());
        let (url2, host2) =
            upload_by_server_with_session(ping, ImageProvider::FreeImage, &mut session)
                .expect("2nd upload should go directly to active provider");
        println!("Shot 2 => ({host2}) {url2}");
    }

    #[test]
    #[ignore]
    fn test_live_freeimage_authenticated_upload() {
        let ping = Path::new("../Go_Version/test_ping.jpg");
        assert!(ping.is_file());
        let creds = load_freeimage_credentials().expect("freeimage_account.txt should load");
        assert_eq!(creds.username, "jinwoostream");
        let url = upload_to_freeimage_host(ping).expect("authenticated upload should succeed");
        println!("Live FreeImage URL: {url}");
        assert!(url.starts_with("https://iili.io/") || url.starts_with("https://freeimage.host/"));
    }
}
