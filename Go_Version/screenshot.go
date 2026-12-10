package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"io"
	"math/rand"
	"mime/multipart"
	"net/http"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

// AmbilScreenshot mengambil N screenshot acak dari video
func takeScreenshots(filePath string, durationSec float64, count int) (string, []string, []string, error) {
	tempDir, err := os.MkdirTemp("", "jinwoodescription_shots_*")
	if err != nil {
		return "", nil, nil, fmt.Errorf("gagal membuat folder sementara: %v", err)
	}

	ffmpegBin := resolveBinary("ffmpeg")
	var fullPaths []string
	var thumbPaths []string
	rng := rand.New(rand.NewSource(time.Now().UnixNano()))

	safeStart := 0.0
	interval := 0.1
	if durationSec > 2.0 {
		safeStart = durationSec * 0.35
		safeEnd := durationSec * 0.65
		interval = (safeEnd - safeStart) / float64(count)
	} else if durationSec > 0 && count > 0 {
		interval = durationSec / float64(count)
	}

	for i := 0; i < count; i++ {
		baseTime := safeStart + (interval * float64(i)) + (interval / 2.0)
		wiggle := (rng.Float64() - 0.5) * (interval * 0.4)
		finalTime := baseTime + wiggle
		if finalTime < 0 {
			finalTime = 0
		}
		timeStr := fmt.Sprintf("%.3f", finalTime)

		outPath := filepath.Join(tempDir, fmt.Sprintf("thumb_%d_full.jpg", i))
		thumbPath := filepath.Join(tempDir, fmt.Sprintf("thumb_%d_small.jpg", i))

		cmdFull := exec.Command(ffmpegBin, "-y", "-ss", timeStr, "-i", filePath, "-vframes", "1", "-q:v", "2", outPath)
		var stderr bytes.Buffer
		cmdFull.Stderr = &stderr
		if err := cmdFull.Run(); err != nil {
			_ = os.RemoveAll(tempDir)
			return "", nil, nil, fmt.Errorf("gagal ambil screenshot full (%s): %v\n%s", ffmpegBin, err, stderr.String())
		}

		cmdThumb := exec.Command(ffmpegBin, "-y", "-i", outPath, "-vf", "scale=500:-1", "-q:v", "2", thumbPath)
		var stderrThumb bytes.Buffer
		cmdThumb.Stderr = &stderrThumb
		if err := cmdThumb.Run(); err != nil {
			_ = os.RemoveAll(tempDir)
			return "", nil, nil, fmt.Errorf("gagal buat thumbnail: %v\n%s", err, stderrThumb.String())
		}

		fullPaths = append(fullPaths, outPath)
		thumbPaths = append(thumbPaths, thumbPath)
	}

	return tempDir, fullPaths, thumbPaths, nil
}

// getServerDisplayName memberikan nama lengkap server berdasarkan opsi yang dipilih
func getServerDisplayName(choice string) string {
	choice = strings.ToLower(strings.TrimSpace(choice))
	switch choice {
	case "2", "freeimage", "iili":
		return "FreeImage.host (iili.io)"
	case "3", "lewd", "lewdpics":
		return "Lewd.pics"
	case "4", "pomf", "pomf2":
		return "Pomf2 (pomf2.lain.la)"
	case "5", "sxcu":
		return "Sxcu.net"
	case "6", "x0", "x0at":
		return "x0.at"
	case "7", "imgbb":
		return "ImgBB (imgbb.com)"
	default:
		return "Catbox.moe"
	}
}

// uploadByServer mengunggah screenshot ke server pilihan pengguna dengan auto-fallback jika terkena 429 / error
func uploadByServer(filePath, choice string) (string, string, error) {
	choice = strings.ToLower(strings.TrimSpace(choice))

	// Tentukan urutan prioritas server berdasarkan pilihan user
	var serverList []string
	switch choice {
	case "2", "freeimage", "iili":
		serverList = []string{"freeimage", "lewd", "catbox", "pomf2", "sxcu", "x0"}
	case "3", "lewd", "lewdpics":
		serverList = []string{"lewd", "freeimage", "catbox", "pomf2", "sxcu", "x0"}
	case "4", "pomf", "pomf2":
		serverList = []string{"pomf2", "freeimage", "lewd", "sxcu", "catbox", "x0"}
	case "5", "sxcu":
		serverList = []string{"sxcu", "freeimage", "lewd", "pomf2", "catbox", "x0"}
	case "6", "x0", "x0at":
		serverList = []string{"x0", "freeimage", "lewd", "catbox", "pomf2", "sxcu"}
	case "7", "imgbb":
		serverList = []string{"imgbb", "freeimage", "lewd", "catbox", "pomf2", "sxcu"}
	default: // "1", "catbox", atau kosong
		serverList = []string{"catbox", "freeimage", "lewd", "pomf2", "sxcu", "x0"}
	}

	var lastErr error
	for idx, s := range serverList {
		var url string
		var err error
		var name string

		switch s {
		case "freeimage":
			name = "FreeImage.host"
			url, err = uploadToFreeImageHost(filePath)
		case "lewd":
			name = "Lewd.pics"
			url, err = uploadToLewdPics(filePath)
		case "x0":
			name = "x0.at"
			url, err = uploadToX0(filePath)
		case "pomf2":
			name = "Pomf2"
			url, err = uploadToPomf2(filePath)
		case "sxcu":
			name = "Sxcu.net"
			url, err = uploadToSxcu(filePath)
		case "imgbb":
			name = "ImgBB"
			key := getImgBBKey()
			if key == "" {
				err = fmt.Errorf("API key ImgBB belum diisi di imgbb_key.txt")
			} else {
				url, err = uploadToImgBB(filePath, key)
			}
		case "catbox":
			name = "Catbox.moe"
			url, err = uploadToCatbox(filePath)
		}

		if err == nil && url != "" {
			return url, name, nil
		}

		lastErr = err
		// Jika gagal dan masih ada server cadangan, tampilkan info pengalihan
		if idx < len(serverList)-1 {
			nextServer := serverList[idx+1]
			nextName := getServerDisplayName(nextServer)
			fmt.Printf("     [Warning] %s gagal (%v). Mengalihkan otomatis ke %s...\n", name, err, nextName)
			time.Sleep(1 * time.Second)
		}
	}

	return "", "", fmt.Errorf("semua server upload gagal: %v", lastErr)
}

// 1. Upload ke Catbox.moe dengan retry otomatis
func uploadToCatbox(filePath string) (string, error) {
	var lastErr error
	for attempt := 1; attempt <= 3; attempt++ {
		url, err := doUploadCatbox(filePath)
		if err == nil && url != "" {
			return url, nil
		}
		lastErr = err
		if attempt < 3 {
			fmt.Printf("     [Warning] Catbox percobaan %d gagal: %v. Mengulang dalam 2 detik...\n", attempt, err)
			time.Sleep(2 * time.Second)
		}
	}
	return "", fmt.Errorf("gagal upload ke Catbox setelah 3 percobaan: %v", lastErr)
}

func doUploadCatbox(filePath string) (string, error) {
	file, err := os.Open(filePath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	body := &bytes.Buffer{}
	writer := multipart.NewWriter(body)

	_ = writer.WriteField("reqtype", "fileupload")

	part, err := writer.CreateFormFile("fileToUpload", filepath.Base(filePath))
	if err != nil {
		return "", err
	}
	if _, err := io.Copy(part, file); err != nil {
		return "", err
	}
	if err := writer.Close(); err != nil {
		return "", err
	}

	req, err := http.NewRequest("POST", "https://catbox.moe/user/api.php", body)
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())
	req.Header.Set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")

	client := &http.Client{Timeout: 30 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	result := strings.TrimSpace(string(respBody))
	if !strings.HasPrefix(result, "http") {
		return "", fmt.Errorf("respons tidak valid: %s", result)
	}

	return result, nil
}

// 2. Upload ke Pomf2 (pomf2.lain.la) dengan retry jika terkena 429
type pomfResponse struct {
	Success bool `json:"success"`
	Files   []struct {
		URL  string `json:"url"`
		Name string `json:"name"`
	} `json:"files"`
	Description string `json:"description"`
}

func uploadToPomf2(filePath string) (string, error) {
	var lastErr error
	for attempt := 1; attempt <= 2; attempt++ {
		url, err := doUploadPomf2(filePath)
		if err == nil && url != "" {
			return url, nil
		}
		lastErr = err
		// Jika terkena 429 rate limit, jeda 2 detik sebelum mencoba lagi
		if strings.Contains(err.Error(), "429") && attempt < 2 {
			fmt.Println("     [Wait] Pomf2 rate limit (429). Menunggu 2 detik...")
			time.Sleep(2 * time.Second)
			continue
		}
		break
	}
	return "", lastErr
}

func doUploadPomf2(filePath string) (string, error) {
	file, err := os.Open(filePath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	body := &bytes.Buffer{}
	writer := multipart.NewWriter(body)

	part, err := writer.CreateFormFile("files[]", filepath.Base(filePath))
	if err != nil {
		return "", err
	}
	if _, err := io.Copy(part, file); err != nil {
		return "", err
	}
	if err := writer.Close(); err != nil {
		return "", err
	}

	req, err := http.NewRequest("POST", "https://pomf2.lain.la/upload.php", body)
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())
	req.Header.Set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")

	client := &http.Client{Timeout: 20 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	var res pomfResponse
	if err := json.Unmarshal(respBody, &res); err != nil {
		return "", err
	}

	if !res.Success || len(res.Files) == 0 || res.Files[0].URL == "" {
		return "", fmt.Errorf("upload Pomf2 gagal: %s", string(respBody))
	}

	return res.Files[0].URL, nil
}

// 3. Upload ke Sxcu.net dengan retry jika terkena 429
type sxcuResponse struct {
	ID    string `json:"id"`
	URL   string `json:"url"`
	Thumb string `json:"thumb"`
	Error string `json:"error"`
}

func uploadToSxcu(filePath string) (string, error) {
	var lastErr error
	for attempt := 1; attempt <= 2; attempt++ {
		url, err := doUploadSxcu(filePath)
		if err == nil && url != "" {
			return url, nil
		}
		lastErr = err
		// Jika terkena 429 rate limit, jeda 2 detik sebelum mencoba lagi
		if strings.Contains(err.Error(), "429") && attempt < 2 {
			fmt.Println("     [Wait] Sxcu rate limit (429). Menunggu 2 detik...")
			time.Sleep(2 * time.Second)
			continue
		}
		break
	}
	return "", lastErr
}

func doUploadSxcu(filePath string) (string, error) {
	file, err := os.Open(filePath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	body := &bytes.Buffer{}
	writer := multipart.NewWriter(body)

	part, err := writer.CreateFormFile("file", filepath.Base(filePath))
	if err != nil {
		return "", err
	}
	if _, err := io.Copy(part, file); err != nil {
		return "", err
	}
	if err := writer.Close(); err != nil {
		return "", err
	}

	req, err := http.NewRequest("POST", "https://sxcu.net/api/files/create", body)
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())
	req.Header.Set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")

	client := &http.Client{Timeout: 20 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	var res sxcuResponse
	if err := json.Unmarshal(respBody, &res); err != nil {
		return "", err
	}

	if res.ID == "" {
		return "", fmt.Errorf("upload sxcu gagal: %s", string(respBody))
	}

	directURL := fmt.Sprintf("https://sxcu.net/%s.jpeg", res.ID)
	return directURL, nil
}

// 4. Upload ke ImgBB (imgbb.com)
type imgbbResponse struct {
	Data struct {
		URL string `json:"url"`
	} `json:"data"`
	Success bool `json:"success"`
}

func uploadToImgBB(filePath, apiKey string) (string, error) {
	file, err := os.Open(filePath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	body := &bytes.Buffer{}
	writer := multipart.NewWriter(body)

	part, err := writer.CreateFormFile("image", filepath.Base(filePath))
	if err != nil {
		return "", err
	}
	if _, err := io.Copy(part, file); err != nil {
		return "", err
	}
	if err := writer.Close(); err != nil {
		return "", err
	}

	reqURL := fmt.Sprintf("https://api.imgbb.com/1/upload?key=%s", apiKey)
	req, err := http.NewRequest("POST", reqURL, body)
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())

	client := &http.Client{Timeout: 20 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	var res imgbbResponse
	if err := json.Unmarshal(respBody, &res); err != nil {
		return "", err
	}
	if !res.Success || res.Data.URL == "" {
		return "", fmt.Errorf("upload ImgBB gagal: %s", string(respBody))
	}

	return res.Data.URL, nil
}

func getImgBBKey() string {
	if path := findBundledFile("imgbb_key.txt"); path != "" {
		if data, err := os.ReadFile(path); err == nil {
			lines := strings.Split(string(data), "\n")
			for _, line := range lines {
				line = strings.TrimSpace(line)
				if line != "" && !strings.HasPrefix(line, "#") {
					return line
				}
			}
		}
	}
	return strings.TrimSpace(os.Getenv("IMGBB_API_KEY"))
}

// 5. Upload ke FreeImage.host (iili.io) - Cloudflare CDN, tanpa registrasi untuk user
type freeImageResponse struct {
	StatusCode int `json:"status_code"`
	Image      struct {
		URL string `json:"url"`
	} `json:"image"`
	Error struct {
		Message string `json:"message"`
	} `json:"error"`
}

func uploadToFreeImageHost(filePath string) (string, error) {
	file, err := os.Open(filePath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	body := &bytes.Buffer{}
	writer := multipart.NewWriter(body)

	_ = writer.WriteField("key", "6d207e02198a847aa98d0a2a901485a5")
	_ = writer.WriteField("action", "upload")
	_ = writer.WriteField("format", "json")

	part, err := writer.CreateFormFile("source", filepath.Base(filePath))
	if err != nil {
		return "", err
	}
	if _, err := io.Copy(part, file); err != nil {
		return "", err
	}
	if err := writer.Close(); err != nil {
		return "", err
	}

	req, err := http.NewRequest("POST", "https://freeimage.host/api/1/upload", body)
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())
	req.Header.Set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")

	client := &http.Client{Timeout: 30 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	var res freeImageResponse
	if err := json.Unmarshal(respBody, &res); err != nil {
		return "", err
	}

	if res.StatusCode != 200 || res.Image.URL == "" {
		errMsg := res.Error.Message
		if errMsg == "" {
			errMsg = string(respBody)
		}
		return "", fmt.Errorf("upload FreeImage gagal: %s", errMsg)
	}

	return res.Image.URL, nil
}

// 6. Upload ke Lewd.pics - 100% Free, direct link, tanpa API Key
func uploadToLewdPics(filePath string) (string, error) {
	file, err := os.Open(filePath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	body := &bytes.Buffer{}
	writer := multipart.NewWriter(body)

	_ = writer.WriteField("curl2", "1")

	part, err := writer.CreateFormFile("fileToUpload", filepath.Base(filePath))
	if err != nil {
		return "", err
	}
	if _, err := io.Copy(part, file); err != nil {
		return "", err
	}
	if err := writer.Close(); err != nil {
		return "", err
	}

	req, err := http.NewRequest("POST", "https://lewd.pics/p/", body)
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())
	req.Header.Set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")

	client := &http.Client{Timeout: 30 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	raw := strings.TrimSpace(string(respBody))
	if !strings.HasPrefix(raw, "http") {
		return "", fmt.Errorf("respons tidak valid: %s", raw)
	}

	directURL := strings.Replace(raw, "?i=", "", 1)
	return directURL, nil
}

// 7. Upload ke x0.at - Minimalis, cepat, tanpa API Key
func uploadToX0(filePath string) (string, error) {
	file, err := os.Open(filePath)
	if err != nil {
		return "", err
	}
	defer file.Close()

	body := &bytes.Buffer{}
	writer := multipart.NewWriter(body)

	part, err := writer.CreateFormFile("file", filepath.Base(filePath))
	if err != nil {
		return "", err
	}
	if _, err := io.Copy(part, file); err != nil {
		return "", err
	}
	if err := writer.Close(); err != nil {
		return "", err
	}

	req, err := http.NewRequest("POST", "https://x0.at/", body)
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", writer.FormDataContentType())
	req.Header.Set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64)")

	client := &http.Client{Timeout: 30 * time.Second}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	respBody, err := io.ReadAll(resp.Body)
	if err != nil {
		return "", err
	}

	if resp.StatusCode != http.StatusOK {
		return "", fmt.Errorf("HTTP %d: %s", resp.StatusCode, string(respBody))
	}

	raw := strings.TrimSpace(string(respBody))
	if !strings.HasPrefix(raw, "http") {
		return "", fmt.Errorf("respons tidak valid: %s", raw)
	}

	return raw, nil
}

