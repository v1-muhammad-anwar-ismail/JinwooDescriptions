package main

import (
	"bytes"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"text/template"
)

const markdownTpl = `# {{.Title}}

Silakan Unduh Episode pada icon unduh diatas!

---

### Encoding Info
* **Encoder:** JinwooStream
* **Concept:** Maximum visual quality at minimum file size.

#### Video
| Source | Resolution | Codec | Bitrate |
| :--- | :--- | :--- | :--- |
{{range .VideoRows}}| {{.Source}} | {{.Resolution}} | {{.Codec}} | {{.Bitrate}} |
{{end}}

#### Audio
| Track | Language | Codec | Channels | Bitrate | Default |
| :--- | :--- | :--- | :--- | :--- | :--- |
{{range .AudioRows}}| {{.Track}} | {{.Language}} | {{.Codec}} | {{.Channels}} | {{.Bitrate}} | {{.Default}} |
{{end}}

#### Subtitles (Softsub)
| Track | Language | Format | Default |
| :--- | :--- | :--- | :--- |
{{range .SubRows}}| {{.Track}} | {{.Language}} | {{.Format}} | {{.Default}} |
{{end}}

---

### Screenshots
*(Klik gambar untuk melihat resolusi penuh)*

{{.ScreenshotTable}}
`

type MarkdownData struct {
	Title           string
	StreamURL       string
	VideoRows       []VideoRow
	AudioRows       []AudioRow
	SubRows         []SubRow
	ScreenshotTable string
}

type VideoRow struct{ Source, Resolution, Codec, Bitrate string }
type AudioRow struct{ Track, Language, Codec, Channels, Bitrate, Default string }
type SubRow struct{ Track, Language, Format, Default string }

func getFullLanguage(code string) string {
	code = strings.ToLower(code)
	switch code {
	case "ind", "id": return "Indonesian"
	case "eng", "en": return "English"
	case "jpn", "ja": return "Japanese"
	case "ara", "ar": return "Arabic"
	case "chi", "zh", "zho": return "Chinese"
	case "hrv", "hr": return "Croatian"
	case "cze", "cs", "ces": return "Czech"
	case "dan", "da": return "Danish"
	case "dut", "nl", "nld": return "Dutch"
	case "fin", "fi": return "Finnish"
	case "fre", "fra", "fr": return "French"
	case "fil", "tl": return "Filipino"
	case "ger", "deu", "de": return "German"
	case "gre", "ell", "el": return "Greek"
	case "heb", "he": return "Hebrew"
	case "hin", "hi": return "Hindi"
	case "hun", "hu": return "Hungarian"
	case "ita", "it": return "Italian"
	case "kor", "ko": return "Korean"
	case "may", "ms", "msa": return "Malay"
	case "nor", "no": return "Norwegian"
	case "pol", "pl": return "Polish"
	case "por", "pt": return "Portuguese"
	case "rum", "ron", "ro": return "Romanian"
	case "rus", "ru": return "Russian"
	case "spa", "es": return "Spanish"
	case "swe", "sv": return "Swedish"
	case "tha", "th": return "Thai"
	case "tur", "tr": return "Turkish"
	case "ukr", "uk": return "Ukrainian"
	case "vie", "vi": return "Vietnamese"
	default:
		if code == "" {
			return "Unknown"
		}
		return strings.ToUpper(code)
	}
}

func buildMarkdown(fileName, customTitle, customURL string, meta *MediaMetadata, fullURLs []string, thumbURLs []string) (string, error) {
	base := strings.TrimSuffix(filepath.Base(fileName), filepath.Ext(fileName))

	// Prioritaskan judul yang diinputkan pengguna sebelum proses
	title := customTitle
	if title == "" {
		title = base
		parts := strings.Split(base, "-")
		if len(parts) < 6 {
			parts = strings.Split(base, "_")
		}

		if len(parts) >= 6 && parts[0] == "JinwooStream" {
			animeTitle := strings.ReplaceAll(parts[1], "_", " ")
			ep := parts[2]
			res := parts[3]
			codecStr := "Unknown"
			if len(meta.Video) > 0 {
				c := strings.ToLower(meta.Video[0].CodecName)
				switch c {
				case "hevc", "h265":
					codecStr = "HEVC x265"
				case "h264", "avc":
					codecStr = "H.264"
				case "av1":
					codecStr = "AV1"
				default:
					codecStr = strings.ToUpper(c)
				}
			}

			dub := parts[4]
			sub := strings.Join(parts[5:], "-")

			// [JinwooDescriptions] Tensei Shitara Slime Datta Ken S4 - 01 [1080p HEVC x265][DubJPEN-MultiSub]
			title = fmt.Sprintf("[JinwooDescriptions] %s - %s [%s %s][%s-%s]", animeTitle, ep, res, codecStr, dub, sub)
		}
	}

	data := MarkdownData{
		Title:     title,
		StreamURL: customURL,
	}

	// Build Screenshot 2-Column Table using Thumbnails (dengan pengecekan aman agar tidak panic)
	var sbScreenshots strings.Builder
	if len(fullURLs) > 0 {
		sbScreenshots.WriteString("| | |\n| :---: | :---: |\n")
		for i := 0; i < len(fullURLs); i += 2 {
			thumb1 := fullURLs[i]
			if i < len(thumbURLs) && thumbURLs[i] != "" {
				thumb1 = thumbURLs[i]
			}
			img1 := fmt.Sprintf("[![Screenshot](%s)](%s)", thumb1, fullURLs[i])

			img2 := ""
			if i+1 < len(fullURLs) {
				thumb2 := fullURLs[i+1]
				if i+1 < len(thumbURLs) && thumbURLs[i+1] != "" {
					thumb2 = thumbURLs[i+1]
				}
				img2 = fmt.Sprintf("[![Screenshot](%s)](%s)", thumb2, fullURLs[i+1])
			}
			sbScreenshots.WriteString(fmt.Sprintf("| %s | %s |\n", img1, img2))
		}
	}
	data.ScreenshotTable = sbScreenshots.String()

	// Build Video Row
	for _, v := range meta.Video {
		bitrate := v.BitRate
		if bitrate == "" {
			bitrate = "VBR" // MKV sering tidak mencatat bitrate per track
		}
		
		codecStr := v.CodecName
		c := strings.ToLower(codecStr)
		switch c {
		case "hevc", "h265":
			codecStr = "HEVC x265"
		case "h264", "avc":
			codecStr = "H.264"
		case "av1":
			codecStr = "AV1"
		default:
			if c != "" {
				codecStr = strings.ToUpper(c)
			} else {
				codecStr = "Unknown"
			}
		}

		data.VideoRows = append(data.VideoRows, VideoRow{
			Source:     "Unknown (WEB-DL)",
			Resolution: fmt.Sprintf("%dx%d", v.Width, v.Height),
			Codec:      codecStr,
			Bitrate:    bitrate,
		})
	}

	// Build Audio Row
	for i, a := range meta.Audio {
		lang := a.Tags.Language
		if lang == "" {
			lang = "Unknown"
		}
		def := "No"
		if a.Disposition.Default == 1 {
			def = "Yes"
		}
		bitrate := a.BitRate
		if bitrate == "" {
			bitrate = "VBR"
		}
		data.AudioRows = append(data.AudioRows, AudioRow{
			Track:    fmt.Sprintf("%d", i+1),
			Language: getFullLanguage(lang),
			Codec:    a.CodecName,
			Channels: fmt.Sprintf("%d", a.Channels),
			Bitrate:  bitrate,
			Default:  def,
		})
	}

	// Build Subtitle Row
	for i, s := range meta.Subtitle {
		lang := s.Tags.Language
		if lang == "" {
			lang = s.Tags.Title
		}
		if lang == "" {
			lang = "Unknown"
		}
		def := "No"
		if s.Disposition.Default == 1 {
			def = "Yes"
		}
		langName := getFullLanguage(lang)
		titleTag := s.Tags.Title
		if titleTag != "" && !strings.EqualFold(titleTag, lang) {
			langName = fmt.Sprintf("%s (%s)", langName, titleTag)
		}

		data.SubRows = append(data.SubRows, SubRow{
			Track:    fmt.Sprintf("%d", i+1),
			Language: langName,
			Format:   s.CodecName,
			Default:  def,
		})
	}

	// Render
	tmpl, err := template.New("markdown").Parse(markdownTpl)
	if err != nil {
		return "", err
	}

	var buf bytes.Buffer
	if err := tmpl.Execute(&buf, data); err != nil {
		return "", err
	}

	return buf.String(), nil
}

func saveMarkdown(outDir, fileName, content string) error {
	outName := filepath.Join(outDir, strings.TrimSuffix(filepath.Base(fileName), filepath.Ext(fileName))+"_description.md")
	return os.WriteFile(outName, []byte(content), 0644)
}
