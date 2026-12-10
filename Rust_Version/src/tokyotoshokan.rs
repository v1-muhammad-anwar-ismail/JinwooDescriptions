use std::env;
use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use reqwest::blocking::Client;

use crate::parser::find_bundled_file;

/// Membaca API key Tokyo Toshokan dari env `TOKYOTOSHO_API_KEY` atau file `tokyotosho_key.txt`.
pub fn get_tokyo_tosho_api_key() -> Option<String> {
    if let Ok(val) = env::var("TOKYOTOSHO_API_KEY") {
        let trimmed = val.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    if let Some(key_file) = find_bundled_file("tokyotosho_key.txt") {
        if let Ok(content) = fs::read_to_string(key_file) {
            for line in content.lines() {
                let trimmed = line.trim();
                if !trimmed.is_empty() && !trimmed.starts_with('#') {
                    return Some(trimmed.to_string());
                }
            }
        }
    }

    None
}

/// Mengunggah file `.torrent` ke filebin.net agar mendapatkan URL langsung untuk Tokyo Toshokan.
pub fn upload_torrent_to_filebin(file_path: &Path) -> Result<String> {
    let file_data =
        fs::read(file_path).with_context(|| format!("gagal membaca file torrent: {}", file_path.display()))?;

    let bin_id = format!("jinwoo-{}", Utc::now().timestamp());
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| anyhow!("nama file torrent tidak valid"))?;

    let encoded_name = urlencoding::encode(file_name);
    let upload_url = format!("https://filebin.net/{bin_id}/{encoded_name}");

    let client = Client::builder()
        .timeout(Duration::from_secs(45))
        .build()
        .context("gagal membuat HTTP client")?;

    let resp = client
        .post(&upload_url)
        .header("Content-Type", "application/x-bittorrent")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .body(file_data)
        .send()
        .context("gagal mengirim request upload ke filebin.net")?;

    let status = resp.status();
    if !status.is_success() {
        let body = resp.text().unwrap_or_default();
        return Err(anyhow!("upload gagal dengan status {}: {}", status.as_u16(), body));
    }

    Ok(upload_url)
}

/// Mengirimkan data rilis ke API Tokyo Toshokan (`https://www.tokyotosho.info/new.php`).
pub fn submit_to_tokyo_toshokan(
    torrent_url: &str,
    comment: &str,
    website: &str,
    api_key: &str,
) -> Result<String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .context("gagal membuat HTTP client")?;

    let params = [
        ("type", "1"),
        ("url", torrent_url),
        ("comment", comment),
        ("website", website),
        ("apikey", api_key),
        ("send", "true"),
    ];

    let resp = client
        .post("https://www.tokyotosho.info/new.php")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")
        .form(&params)
        .send()
        .context("gagal mengirim form ke Tokyo Toshokan")?;

    let body = resp.text().unwrap_or_default();
    let trimmed = body.trim();
    if trimmed.starts_with("OK") {
        Ok(trimmed.to_string())
    } else {
        Err(anyhow!("pesan error dari tokyo toshokan: {}", trimmed))
    }
}
