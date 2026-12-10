package tokyotoshokan

import (
	"bytes"
	"fmt"
	"io"
	"net/http"
	"net/url"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// UploadTorrentToUguu mengunggah file .torrent ke filebin.net (nama fungsi tetap dipertahankan)
func UploadTorrentToUguu(filePath string) (string, error) {
	// Membaca seluruh file ke memori agar Content-Length otomatis diset oleh Go
	fileData, err := os.ReadFile(filePath)
	if err != nil {
		return "", err
	}

	// Membuat ID acak berbasis waktu untuk menghindari bentrok nama
	binID := fmt.Sprintf("jinwoo-%d", time.Now().Unix())
	fileName := url.PathEscape(filepath.Base(filePath))
	
	// Filebin.net sangat ramah API dan tidak memblokir Tokyo Toshokan
	uploadURL := fmt.Sprintf("https://filebin.net/%s/%s", binID, fileName)

	req, err := http.NewRequest("POST", uploadURL, bytes.NewReader(fileData))
	if err != nil {
		return "", err
	}
	req.Header.Set("Content-Type", "application/x-bittorrent")
	req.ContentLength = int64(len(fileData)) // Memastikan Content-Length diset secara eksplisit

	client := &http.Client{}
	resp, err := client.Do(req)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	if resp.StatusCode < 200 || resp.StatusCode >= 300 {
		respBody, _ := io.ReadAll(resp.Body)
		return "", fmt.Errorf("upload gagal dengan status %d: %s", resp.StatusCode, string(respBody))
	}

	// URL uploadURL ini sekaligus menjadi URL download langsung bagi Tokyo Toshokan
	return uploadURL, nil
}

// SubmitToTokyoToshokan mengirimkan data rilis ke API Tokyo Toshokan
func SubmitToTokyoToshokan(torrentURL, comment, website, apiKey string) (string, error) {
	data := url.Values{}
	data.Set("type", "1") // Kategori 1 = Anime (English/Umum)
	data.Set("url", torrentURL)
	data.Set("comment", comment)
	data.Set("website", website)
	data.Set("apikey", apiKey)
	data.Set("send", "true")

	resp, err := http.PostForm("https://www.tokyotosho.info/new.php", data)
	if err != nil {
		return "", err
	}
	defer resp.Body.Close()

	bodyBytes, _ := io.ReadAll(resp.Body)
	response := string(bodyBytes)

	// Tokyo Toshokan merespons dengan "OK,ID" jika berhasil
	if strings.HasPrefix(response, "OK") {
		return response, nil
	}
	return "", fmt.Errorf("pesan error dari tokyo toshokan: %s", response)
}
