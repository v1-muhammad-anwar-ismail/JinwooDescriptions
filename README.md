# JinwooDescriptions

Automator deskripsi rilis video anime (`.mp4` / `.mkv`), pengambil screenshot otomatis dengan 7 hosting provider + auto-fallback & session auto-skip, serta integrasi upload `.torrent` ke Tokyo Toshokan.

Tersedia dalam dua versi yang mendukung **Windows** maupun **Linux**:
- **`Rust_Version/`** - Edisi utama modern dengan CLI berwarna (TrueColor), spinner/progress bar, dialog OS bawaan (Windows Explorer COM / Linux Zenity & KDialog), serta auto-skip sesi saat host gambar mengalami gangguan global.
- **`Go_Version/`** - Edisi Go lintas platform (Windows & Linux) dengan dependensi zero-third-party.

---

## Fitur Utama

- **Cross-Platform (Windows & Linux)**:
  - **Windows**: Dialog Open File, Folder Picker, dan Save As bawaan Windows (`IFileOpenDialog` / `IFileSaveDialog` pada Rust, WinForms pada Go).
  - **Linux**: Mendukung **Zenity** (GNOME/GTK) dan **KDialog** (KDE Plasma), serta fallback input path manual di terminal untuk sesi headless/SSH.
- **Drag & Drop + Native Open/Save**:
  - Seret langsung file video (`.mp4`/`.mkv`) atau folder ke terminal / executable (mendukung kutip CMD/Windows Terminal, `& '...'` PowerShell, maupun URI `file:///...` pada Linux desktop).
  - Simpan hasil `.md` ke folder dan nama file mana pun melalui dialog **Save File** (`<nama_video>_description.md` sebagai default).
- **Ekstraksi Metadata & Screenshot Otomatis**:
  - Membaca resolusi, codec, durasi, track audio, dan subtitle via `ffprobe`.
  - Mengambil 6 pasang screenshot (Full-Res + Thumbnail lebar 500px) via `ffmpeg` di rentang aman 35%–65% durasi, lalu membersihkan folder sementara otomatis.
- **7 Hosting Gambar + Auto-Fallback + Session Auto-Skip**:
  1. `Catbox.moe`
  2. `FreeImage.host` (`iili.io`) - mendukung login akun lewat `freeimage_account.txt`
  3. `Lewd.pics`
  4. `Pomf2` (`pomf2.lain.la`)
  5. `Sxcu.net`
  6. `x0.at`
  7. `ImgBB` — memerlukan `imgbb_key.txt`

---

## Persyaratan Sistem

1. **`ffmpeg` dan `ffprobe`** tersedia di folder aplikasi atau di `PATH` sistem:
   - **Windows**: letakkan `ffmpeg.exe` dan `ffprobe.exe` di folder aplikasi atau tambahkan ke `PATH`.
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
- **`tokyotosho_key.txt`** (atau env `TOKYOTOSHO_API_KEY`): API key Tokyo Toshokan untuk fitur upload `.torrent` opsional.

Pada Linux, file konfigurasi juga otomatis dicari di `~/.config/jinwoodescription/`.

---

## Cara Build & Menjalankan

### Rust Version (Direkomendasikan)
```bash
cd Rust_Version
cargo build --release
./target/release/JinwooDescription   # atau JinwooDescription.exe di Windows
```

### Go Version
```bash
cd Go_Version
go build -o JinwooDescription .      # atau -o JinwooDescription.exe di Windows
```
