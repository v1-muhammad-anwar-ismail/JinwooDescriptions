package main

import (
	"bufio"
	"flag"
	"fmt"
	"net/url"
	"os"
	"path/filepath"
	"runtime"
	"sort"
	"strings"
	"time"

	"jinwoodescription/tokyotoshokan"
)

func main() {
	var initialTarget string
	flag.StringVar(&initialTarget, "path", "", "Path file video tunggal atau folder berisi video")
	flag.Parse()

	var initialTargets []string
	if initialTarget != "" {
		initialTargets = append(initialTargets, cleanDragDropInput(initialTarget))
	}
	for _, arg := range flag.Args() {
		cleaned := cleanDragDropInput(arg)
		if cleaned != "" {
			initialTargets = append(initialTargets, cleaned)
		}
	}

	fmt.Println("======================================================")
	fmt.Println("Selamat Datang di JinwooDescriptions Bot (Go Edition)")
	fmt.Println("Platform:", runtime.GOOS+"/"+runtime.GOARCH)
	fmt.Println("======================================================")

	scanner := bufio.NewScanner(os.Stdin)
	var lastDir string

	if len(initialTargets) > 0 {
		lastDir = updateLastDir(initialTargets[0], lastDir)
		processTargets(initialTargets, scanner, &lastDir)
	}

	for {
		fmt.Println("\n======================================================")
		fmt.Println("Pilih aksi atau Drag & Drop file/folder ke layar ini:")
		fmt.Println("  [1] / open   : Buka File Video (.mp4/.mkv) lewat Dialog OS")
		fmt.Println("  [2] / folder : Buka Folder Video lewat Dialog OS")
		fmt.Println("  [0] / keluar : Tutup aplikasi")
		fmt.Print(">> ")

		if !scanner.Scan() {
			break
		}

		raw := strings.TrimSpace(scanner.Text())
		if raw == "" {
			continue
		}
		cleaned := cleanDragDropInput(raw)
		lower := strings.ToLower(cleaned)

		if lower == "keluar" || lower == "exit" || lower == "quit" || lower == "q" || lower == "0" {
			fmt.Println("Terima kasih telah menggunakan JinwooDescriptions. Sampai jumpa!")
			break
		}

		if _, err := os.Stat(cleaned); err == nil {
			lastDir = updateLastDir(cleaned, lastDir)
			processTargets([]string{cleaned}, scanner, &lastDir)
			continue
		}

		switch lower {
		case "1", "o", "open", "file":
			files, err := pickVideoFilesNative(lastDir)
			if err != nil {
				fmt.Printf("[Error] %v\n", err)
			} else if len(files) == 0 {
				fmt.Println("[Info] Pemilihan file video dibatalkan.")
			} else {
				lastDir = updateLastDir(files[0], lastDir)
				processTargets(files, scanner, &lastDir)
			}
		case "2", "f", "folder", "dir":
			dir, err := pickFolderNative(lastDir)
			if err != nil {
				fmt.Printf("[Error] %v\n", err)
			} else if dir == "" {
				fmt.Println("[Info] Pemilihan folder dibatalkan.")
			} else {
				lastDir = updateLastDir(dir, lastDir)
				processTargets([]string{dir}, scanner, &lastDir)
			}
		default:
			processTargets([]string{cleaned}, scanner, &lastDir)
		}
	}

	if err := scanner.Err(); err != nil {
		fmt.Printf("\n[Peringatan] Terjadi kesalahan saat membaca input: %v\n", err)
	}
}

func cleanDragDropInput(raw string) string {
	s := strings.TrimSpace(raw)

	// Tangani prefix PowerShell (& '...')
	if strings.HasPrefix(s, "&") {
		rest := strings.TrimSpace(s[1:])
		if strings.HasPrefix(rest, "'") || strings.HasPrefix(rest, "\"") {
			s = rest
		}
	}

	for (strings.HasPrefix(s, "\"") && strings.HasSuffix(s, "\"") && len(s) >= 2) ||
		(strings.HasPrefix(s, "'") && strings.HasSuffix(s, "'") && len(s) >= 2) {
		s = s[1 : len(s)-1]
	}

	// Tangani Drag & Drop URI Linux (file:///home/user/Video%2001.mkv)
	if strings.HasPrefix(s, "file://") {
		if u, err := url.Parse(s); err == nil {
			if decoded, decErr := url.PathUnescape(u.Path); decErr == nil && decoded != "" {
				s = decoded
				if runtime.GOOS == "windows" && strings.HasPrefix(s, "/") && len(s) > 2 && s[2] == ':' {
					s = s[1:]
				}
			}
		}
	}

	// Tangani spasi ter-escape backslash pada terminal Linux
	if runtime.GOOS != "windows" {
		s = strings.ReplaceAll(s, "\\ ", " ")
	}

	return strings.Trim(strings.TrimSpace(s), "\"'")
}

func updateLastDir(path, current string) string {
	info, err := os.Stat(path)
	if err != nil {
		return current
	}
	if info.IsDir() {
		return path
	}
	return filepath.Dir(path)
}

func processTargets(targets []string, scanner *bufio.Scanner, lastDir *string) {
	var filesToProcess []string

	for _, target := range targets {
		info, err := os.Stat(target)
		if err != nil {
			fmt.Printf("[Error] Gagal membaca path: %v\n", err)
			continue
		}

		if info.IsDir() {
			entries, err := os.ReadDir(target)
			if err != nil {
				fmt.Printf("[Error] Gagal membaca folder: %v\n", err)
				continue
			}
			var dirFiles []string
			for _, entry := range entries {
				if !entry.IsDir() {
					ext := strings.ToLower(filepath.Ext(entry.Name()))
					if ext == ".mp4" || ext == ".mkv" {
						dirFiles = append(dirFiles, filepath.Join(target, entry.Name()))
					}
				}
			}
			sort.Strings(dirFiles)
			filesToProcess = append(filesToProcess, dirFiles...)
		} else {
			ext := strings.ToLower(filepath.Ext(target))
			if ext == ".mp4" || ext == ".mkv" {
				filesToProcess = append(filesToProcess, target)
			} else {
				fmt.Printf("[Info] Melewati %s (hanya mendukung .mp4 dan .mkv)\n", filepath.Base(target))
			}
		}
	}

	if len(filesToProcess) == 0 {
		fmt.Println("[Info] Tidak ada file video yang ditemukan untuk diproses.")
		return
	}

	fmt.Printf("\nDitemukan %d file video untuk diproses.\n", len(filesToProcess))

	for i, file := range filesToProcess {
		fmt.Printf("\n[%d/%d] Mempersiapkan: %s\n", i+1, len(filesToProcess), filepath.Base(file))

		fmt.Print("  -> Masukkan Judul Anime (Kosongkan untuk otomatis dari nama file): ")
		scanner.Scan()
		customTitle := strings.TrimSpace(scanner.Text())

		fmt.Print("  -> Masukkan URL Streaming/DDL JinwooStream (Kosongkan untuk default): ")
		scanner.Scan()
		customURL := strings.TrimSpace(scanner.Text())
		if customURL == "" {
			customURL = "https://v1.jinwoostream.lol"
		}

		fmt.Println("  -> Pilih Server Screenshot:")
		fmt.Println("     1. Catbox.moe (Default - Format aman untuk WA)")
		fmt.Println("     2. FreeImage.host / iili.io (Cloudflare CDN - Gratis & Anti-Limit)")
		fmt.Println("     3. Lewd.pics (Gratis tanpa API key - Stabil)")
		fmt.Println("     4. Pomf2 (pomf2.lain.la - Gratis & Cepat)")
		fmt.Println("     5. Sxcu.net (Cloudflare CDN Singapore - Gratis)")
		fmt.Println("     6. x0.at (Minimalis & Cepat - Tanpa API key)")
		fmt.Println("     7. ImgBB (imgbb.com - Memerlukan imgbb_key.txt)")
		fmt.Print("     Pilihan [1-7, tekan Enter untuk Catbox]: ")
		scanner.Scan()
		serverChoice := strings.TrimSpace(scanner.Text())
		if serverChoice == "" {
			serverChoice = "1"
		}
		serverName := getServerDisplayName(serverChoice)
		fmt.Printf("  -> Menggunakan server: %s\n", serverName)

		fmt.Println("  -> Membaca metadata (ffprobe)...")
		meta, err := parseMedia(file)
		if err != nil {
			fmt.Printf("  [Error] Gagal parse media: %v\n", err)
			continue
		}

		fmt.Println("  -> Mengambil 12 Gambar (6 Full + 6 Thumbnail)...")
		tempDir, fullThumbs, smallThumbs, err := takeScreenshots(file, meta.DurationSec, 6)
		if err != nil {
			fmt.Printf("  [Error] Gagal ambil screenshot: %v\n", err)
			continue
		}

		var fullURLs []string
		var thumbURLs []string

		for idx, full := range fullThumbs {
			if idx > 0 {
				time.Sleep(1 * time.Second)
			}
			fmt.Printf("  -> Uploading Full-Res %d/6 ke %s...\n", idx+1, serverName)
			imgURL, host, err := uploadByServer(full, serverChoice)
			if err != nil {
				fmt.Printf("  [Error] Gagal upload full %d (%s): %v\n", idx+1, host, err)
				continue
			}
			fmt.Printf("     [Berhasil] (%s) %s\n", host, imgURL)
			fullURLs = append(fullURLs, imgURL)
		}

		for idx, small := range smallThumbs {
			time.Sleep(1 * time.Second)
			fmt.Printf("  -> Uploading Thumbnail %d/6 ke %s...\n", idx+1, serverName)
			imgURL, host, err := uploadByServer(small, serverChoice)
			if err != nil {
				fmt.Printf("  [Error] Gagal upload thumbnail %d (%s): %v\n", idx+1, host, err)
				continue
			}
			fmt.Printf("     [Berhasil] (%s) %s\n", host, imgURL)
			thumbURLs = append(thumbURLs, imgURL)
		}
		_ = os.RemoveAll(tempDir)

		fmt.Println("  -> Membuat template Markdown...")
		md, err := buildMarkdown(file, customTitle, customURL, meta, fullURLs, thumbURLs)
		if err != nil {
			fmt.Printf("  [Error] Gagal membuat markdown: %v\n", err)
			continue
		}

		baseName := strings.TrimSuffix(filepath.Base(file), filepath.Ext(file))
		defaultMDName := baseName + "_description.md"
		savedPath := saveMarkdownInteractive(file, defaultMDName, md, fullURLs, scanner)
		if savedPath != "" {
			fmt.Printf("  [SELESAI] File markdown berhasil disimpan ke: %s\n", savedPath)
		}

		// --- OTOMATISASI TOKYO TOSHOKAN ---
		fmt.Println("\n  ======================================================")
		fmt.Println("  [OPSIONAL] OTOMATIS UPLOAD KE TOKYO TOSHOKAN")
		fmt.Print("  -> Drag & Drop file .torrent, ketik 'open' untuk Dialog OS, atau Enter/'skip' untuk lewati: ")

		scanner.Scan()
		torrentInput := cleanDragDropInput(scanner.Text())
		lowerTorrent := strings.ToLower(torrentInput)

		if lowerTorrent != "skip" && lowerTorrent != "s" && torrentInput != "" {
			if (lowerTorrent == "open" || lowerTorrent == "1" || lowerTorrent == "browse") {
				if _, statErr := os.Stat(torrentInput); statErr != nil {
					picked, pickErr := pickTorrentNative(filepath.Dir(file))
					if pickErr != nil {
						fmt.Printf("  [Error] %v\n", pickErr)
						continue
					}
					if picked == "" {
						fmt.Println("  [Info] Pemilihan file .torrent dibatalkan.")
						continue
					}
					torrentInput = picked
				}
			}

			fmt.Println("  -> [1/2] Mengunggah file .torrent ke filebin.net...")
			torrentURL, err := tokyotoshokan.UploadTorrentToUguu(torrentInput)
			if err != nil {
				fmt.Printf("  [Error] Gagal upload ke filebin: %v\n", err)
			} else {
				fmt.Printf("  -> [Berhasil] URL Torrent: %s\n", torrentURL)

				apiKey := getTokyoToshoKey()
				if apiKey == "" {
					fmt.Println("  [Error] API key Tokyo Toshokan belum diisi di tokyotosho_key.txt atau env TOKYOTOSHO_API_KEY.")
				} else {
					fmt.Println("  -> [2/2] Mengirim data ke Tokyo Toshokan API...")
					finalTitle := customTitle
					if finalTitle == "" {
						finalTitle = baseName
					}
					ttComment := fmt.Sprintf("%s - Watch/DDL at JinwooStream!", finalTitle)

					ttResp, err := tokyotoshokan.SubmitToTokyoToshokan(torrentURL, ttComment, customURL, apiKey)
					if err != nil {
						fmt.Printf("  [Error] Gagal submit ke Tokyo Toshokan: %v\n", err)
					} else {
						fmt.Printf("  [SUKSES] Berhasil dipublikasikan! Respons TT: %s\n", ttResp)
					}
				}
			}
		}
		_ = lastDir
	}
}

func saveMarkdownInteractive(videoFile, defaultName, md string, fullURLs []string, scanner *bufio.Scanner) string {
	videoDir := filepath.Dir(videoFile)
	for {
		fmt.Println("  -> Membuka Dialog Save File OS (bebas ubah folder & nama file)...")
		chosen, err := saveMarkdownNative(videoDir, defaultName)
		if err == nil && chosen != "" {
			if mkErr := os.MkdirAll(filepath.Dir(chosen), 0755); mkErr != nil {
				fmt.Printf("  [Error] Gagal membuat folder: %v\n", mkErr)
				continue
			}
			if writeErr := os.WriteFile(chosen, []byte(md), 0644); writeErr != nil {
				fmt.Printf("  [Error] Gagal menulis file: %v\n", writeErr)
				continue
			}
			saveHistory(filepath.Dir(chosen), videoFile, fullURLs)
			return chosen
		}
		if err != nil {
			fmt.Printf("  [Warning] %v\n", err)
		} else {
			fmt.Println("  [Info] Save Dialog dibatalkan.")
		}

		fmt.Println("     [1] Buka ulang Save Dialog OS")
		fmt.Println("     [2] Simpan ke folder default")
		fmt.Println("     [3] Ketik path file tujuan secara manual")
		fmt.Println("     [4] Lewati penyimpanan")
		fmt.Print("     Pilihan [1/2/3/4]: ")
		scanner.Scan()
		switch strings.TrimSpace(scanner.Text()) {
		case "2":
			baseName := strings.TrimSuffix(filepath.Base(videoFile), filepath.Ext(videoFile))
			outDir := filepath.Join(videoDir, baseName)
			if mkErr := os.MkdirAll(outDir, 0755); mkErr != nil {
				fmt.Printf("  [Error] Gagal membuat folder output: %v\n", mkErr)
				continue
			}
			outPath := filepath.Join(outDir, defaultName)
			if writeErr := os.WriteFile(outPath, []byte(md), 0644); writeErr != nil {
				fmt.Printf("  [Error] Gagal menyimpan file markdown: %v\n", writeErr)
				continue
			}
			saveHistory(outDir, videoFile, fullURLs)
			return outPath
		case "3":
			fmt.Print("     Masukkan path file lengkap (mis. /home/user/ep01.md): ")
			scanner.Scan()
			customPath := cleanDragDropInput(scanner.Text())
			if customPath == "" {
				continue
			}
			if mkErr := os.MkdirAll(filepath.Dir(customPath), 0755); mkErr != nil {
				fmt.Printf("  [Error] Gagal membuat folder: %v\n", mkErr)
				continue
			}
			if writeErr := os.WriteFile(customPath, []byte(md), 0644); writeErr != nil {
				fmt.Printf("  [Error] Gagal menyimpan file: %v\n", writeErr)
				continue
			}
			saveHistory(filepath.Dir(customPath), videoFile, fullURLs)
			return customPath
		case "4":
			return ""
		default:
			continue
		}
	}
}

func getTokyoToshoKey() string {
	if path := findBundledFile("tokyotosho_key.txt"); path != "" {
		if data, err := os.ReadFile(path); err == nil {
			for _, line := range strings.Split(string(data), "\n") {
				trimmed := strings.TrimSpace(line)
				if trimmed != "" && !strings.HasPrefix(trimmed, "#") {
					return trimmed
				}
			}
		}
	}
	return strings.TrimSpace(os.Getenv("TOKYOTOSHO_API_KEY"))
}

func saveHistory(outDir, videoFile string, urls []string) {
	historyFile := filepath.Join(outDir, "history_upload.log")

	f, err := os.OpenFile(historyFile, os.O_APPEND|os.O_CREATE|os.O_WRONLY, 0644)
	if err != nil {
		fmt.Printf("  [Warning] Gagal membuat/membaca file histori: %v\n", err)
		return
	}
	defer f.Close()

	timestamp := time.Now().Format("2006-01-02 15:04:05")
	baseName := filepath.Base(videoFile)

	var sb strings.Builder
	sb.WriteString(fmt.Sprintf("[%s] %s\n", timestamp, baseName))
	for _, u := range urls {
		sb.WriteString(fmt.Sprintf("  - %s\n", u))
	}
	sb.WriteString("\n")

	_, _ = f.WriteString(sb.String())
}
