package main

import (
	"bytes"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
)

type FFprobeOutput struct {
	Format struct {
		Duration string `json:"duration"`
		BitRate  string `json:"bit_rate"`
		Size     string `json:"size"`
	} `json:"format"`
	Streams []Stream `json:"streams"`
}

type Stream struct {
	Index              int    `json:"index"`
	CodecType          string `json:"codec_type"`
	CodecName          string `json:"codec_name"`
	Width              int    `json:"width"`
	Height             int    `json:"height"`
	BitRate            string `json:"bit_rate"`
	Tags               Tags   `json:"tags"`
	Disposition        Disp   `json:"disposition"`
	Channels           int    `json:"channels"`
	SampleRate         string `json:"sample_rate"`
	BitsPerRawSample   string `json:"bits_per_raw_sample"`
}

type Tags struct {
	Language string `json:"language"`
	Title    string `json:"title"`
}

type Disp struct {
	Default int `json:"default"`
	Forced  int `json:"forced"`
}

// Struct untuk menampung hasil yang sudah difilter
type MediaMetadata struct {
	RawLog      string
	DurationSec float64
	Format      string
	Video       []Stream
	Audio       []Stream
	Subtitle    []Stream
}

// findBundledFile mencari file pendukung/binary di exe dir, CWD, atau folder saudara.
func findBundledFile(fileName string) string {
	var candidates []string
	if exePath, err := os.Executable(); err == nil {
		exeDir := filepath.Dir(exePath)
		candidates = append(candidates,
			filepath.Join(exeDir, fileName),
			filepath.Join(exeDir, "..", "Go_Version", fileName),
			filepath.Join(exeDir, "..", "Rust_Version", fileName),
		)
	}
	if cwd, err := os.Getwd(); err == nil {
		candidates = append(candidates,
			filepath.Join(cwd, fileName),
			filepath.Join(cwd, "..", "Go_Version", fileName),
			filepath.Join(cwd, "..", "Rust_Version", fileName),
		)
	}
	for _, c := range candidates {
		if info, err := os.Stat(c); err == nil && !info.IsDir() {
			return c
		}
	}
	return ""
}

// resolveBinary mencari executable lintas platform (Windows .exe atau Linux binary/PATH).
func resolveBinary(baseName string) string {
	targetName := baseName
	if runtime.GOOS == "windows" && filepath.Ext(baseName) == "" {
		targetName = baseName + ".exe"
	}
	if found := findBundledFile(targetName); found != "" {
		return found
	}
	if pathBin, err := exec.LookPath(targetName); err == nil {
		return pathBin
	}
	return targetName
}

func parseMedia(filePath string) (*MediaMetadata, error) {
	ffprobeBin := resolveBinary("ffprobe")
	cmdArgs := []string{
		"-v", "quiet",
		"-print_format", "json",
		"-show_format",
		"-show_streams",
		filePath,
	}

	cmd := exec.Command(ffprobeBin, cmdArgs...)
	var out bytes.Buffer
	var stderr bytes.Buffer
	cmd.Stdout = &out
	cmd.Stderr = &stderr
	if err := cmd.Run(); err != nil {
		return nil, fmt.Errorf("gagal menjalankan ffprobe (%s): %v (%s)", ffprobeBin, err, stderr.String())
	}

	rawJSON := out.String()

	var probeData FFprobeOutput
	if err := json.Unmarshal([]byte(rawJSON), &probeData); err != nil {
		return nil, fmt.Errorf("gagal parse output ffprobe: %v", err)
	}

	textCmd := exec.Command(ffprobeBin, "-hide_banner", filePath)
	var textOut bytes.Buffer
	var textErr bytes.Buffer
	textCmd.Stdout = &textOut
	textCmd.Stderr = &textErr
	_ = textCmd.Run()
	rawLog := textErr.String() + textOut.String()

	meta := &MediaMetadata{
		RawLog: rawLog,
	}
	
	fmt.Sscanf(probeData.Format.Duration, "%f", &meta.DurationSec)

	for _, stream := range probeData.Streams {
		switch stream.CodecType {
		case "video":
			meta.Video = append(meta.Video, stream)
		case "audio":
			meta.Audio = append(meta.Audio, stream)
		case "subtitle":
			meta.Subtitle = append(meta.Subtitle, stream)
		}
	}

	return meta, nil
}
