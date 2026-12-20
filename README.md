# JinwooDescriptions

Automator deskripsi rilis anime (`.mkv`) berbasis Rust yang mendukung **Windows** dan **Linux**, dengan deteksi otomatis Season & Episode, pemilihan banyak folder sekaligus, 7 hosting gambar dengan auto-fallback & session auto-skip, serta aksi **When Done** untuk proses unattended.

---

## Fitur Utama

- **Cross-Platform (Windows & Linux)**:
  - **Windows**: Dialog Open File (`.mkv`), Multi-Folder Picker, dan Output Folder Picker bawaan Windows (`IFileOpenDialog`).
  - **Linux**: Mendukung **Zenity** (GNOME/GTK) dan **KDialog** (KDE Plasma), serta fallback input path manual di terminal untuk sesi headless/SSH.
- **Multi-Folder Batch & Scan Sub-Folder `*_Mkv`**:
  - Bisa memilih banyak file `.mkv` atau banyak folder sekaligus lewat menu `[2]` maupun Drag & Drop (mendukung kutip CMD/Windows Terminal, `& '...'` PowerShell, maupun URI `file:///...` pada Linux desktop).
  - Otomatis memindai sub-folder berakhiran `_Mkv` dan hanya memproses file `.mkv`.
- **Deteksi Otomatis Seri, Season & Episode**:
  - Folder/file tanpa token `S2`/`S3`/dst. otomatis dikenali sebagai **Season 1** (`# Judul Anime Episode 1`).
  - Folder/file dengan `S2`, `S3`, dst. otomatis dikenali sebagai **Season 2**, **Season 3**, dst. (`# Judul Anime Season 2 Episode 1`).
  - Nomor episode otomatis diambil dari nama file video `.mkv`.
- **Mode Otomatis Penuh + When Done**:
  - Seluruh input (Judul Anime per seri, Provider Upload, Folder Penyimpanan, dan aksi When Done) ditanyakan di awal.
  - Setelah dimulai, seluruh episode diproses dan disimpan otomatis sebagai `<Judul Episode>.md` di folder tujuan, lalu menjalankan aksi **When Done** (`Do nothing`, `Shutdown`, `Sleep`, `Hibernate`, `Lock System`, `Log off`, atau `Quit JinwooDescriptions`).
- **7 Hosting Gambar + Auto-Fallback + Session Auto-Skip**:
  1. `Catbox.moe`
  2. `FreeImage.host` (`iili.io`) - mendukung login akun lewat `freeimage_account.txt`
  3. `Lewd.pics`
  4. `Pomf2` (`pomf2.lain.la`)
  5. `Sxcu.net`
  6. `x0.at`
  7. `ImgBB` - memerlukan `imgbb_key.txt`

---

## Persyaratan Sistem

1. **`ffmpeg` dan `ffprobe`** tersedia di folder aplikasi atau di `PATH` sistem:
   - **Windows**: letakkan `ffmpeg.exe` dan `ffprobe.exe` di sebelah `JinwooDescription.exe` atau tambahkan ke `PATH`.
   - **Linux (Arch/CachyOS)**: `sudo pacman -S ffmpeg`
   - **Linux (Fedora)**: `sudo dnf install ffmpeg` (via RPM Fusion)
   - **Linux (Ubuntu/Debian/Pop!_OS)**: `sudo apt install ffmpeg`
2. **Dialog GUI Linux (Opsional, direkomendasikan untuk desktop)**:
   - GNOME / XFCE / Cinnamon: install `zenity`
   - KDE Plasma: install `kdialog`

---

## Konfigurasi Opsional (Keys & Akun)

Salin file `.example.txt` sesuai kebutuhan lalu hilangkan `.example` (jangan pernah commit file asli berisi key/password ke Git):

- **`imgbb_key.txt`** (atau env `IMGBB_API_KEY`): API key ImgBB jika ingin memakai server #7.
- **`freeimage_account.txt`** (atau env `FREEIMAGE_USERNAME` & `FREEIMAGE_PASSWORD`): akun FreeImage.host agar tidak terkena limit harian tamu.

Pada Linux, file konfigurasi juga otomatis dicari di `~/.config/jinwoodescription/`.

---

## Cara Build & Menjalankan

```bash
cd Rust_Version
cargo build --release
./target/release/JinwooDescription   # atau JinwooDescription.exe di Windows
```
