package main

import (
	"bytes"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
)

func pickVideoFilesNative(initialDir string) ([]string, error) {
	if runtime.GOOS == "windows" {
		return pickFilesWindows("Pilih File Video (.mp4 / .mkv)", "Video Files (*.mp4;*.mkv)|*.mp4;*.mkv|All Files (*.*)|*.*", initialDir, true)
	}
	return pickFilesLinux("Pilih File Video (.mp4 / .mkv)", "*.mp4 *.mkv", initialDir, true)
}

func pickFolderNative(initialDir string) (string, error) {
	if runtime.GOOS == "windows" {
		return pickFolderWindows("Pilih Folder Berisi Video", initialDir)
	}
	return pickFolderLinux("Pilih Folder Berisi Video", initialDir)
}

func pickTorrentNative(initialDir string) (string, error) {
	if runtime.GOOS == "windows" {
		files, err := pickFilesWindows("Pilih File .torrent", "Torrent Files (*.torrent)|*.torrent|All Files (*.*)|*.*", initialDir, false)
		if err != nil || len(files) == 0 {
			return "", err
		}
		return files[0], nil
	}
	files, err := pickFilesLinux("Pilih File .torrent", "*.torrent", initialDir, false)
	if err != nil || len(files) == 0 {
		return "", err
	}
	return files[0], nil
}

func saveMarkdownNative(initialDir, defaultName string) (string, error) {
	if runtime.GOOS == "windows" {
		return saveFileWindows("Simpan Deskripsi Markdown", defaultName, "Markdown Files (*.md)|*.md|Text Files (*.txt)|*.txt|All Files (*.*)|*.*", initialDir)
	}
	return saveFileLinux("Simpan Deskripsi Markdown", defaultName, initialDir)
}

func escapePS(s string) string {
	return strings.ReplaceAll(s, "'", "''")
}

func runPSDialog(script string) (string, error) {
	cmd := exec.Command("powershell", "-NoProfile", "-STA", "-Command", script)
	var stdout, stderr bytes.Buffer
	cmd.Stdout = &stdout
	cmd.Stderr = &stderr
	if err := cmd.Run(); err != nil {
		return "", fmt.Errorf("dialog Windows gagal: %v (%s)", err, strings.TrimSpace(stderr.String()))
	}
	return strings.TrimSpace(stdout.String()), nil
}

func pickFilesWindows(title, filter, initialDir string, multi bool) ([]string, error) {
	multiFlag := "$false"
	if multi {
		multiFlag = "$true"
	}
	initLine := ""
	if initialDir != "" {
		if st, err := os.Stat(initialDir); err == nil && st.IsDir() {
			initLine = fmt.Sprintf("$dlg.InitialDirectory = '%s'", escapePS(initialDir))
		}
	}
	script := fmt.Sprintf(`Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = '%s'
$dlg.Filter = '%s'
$dlg.Multiselect = %s
%s
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    $dlg.FileNames | ForEach-Object { Write-Output $_ }
}`, escapePS(title), escapePS(filter), multiFlag, initLine)

	out, err := runPSDialog(script)
	if err != nil || out == "" {
		return nil, err
	}
	var paths []string
	for _, line := range strings.Split(out, "\n") {
		p := strings.TrimSpace(line)
		if p != "" {
			paths = append(paths, p)
		}
	}
	return paths, nil
}

func pickFolderWindows(title, initialDir string) (string, error) {
	initLine := ""
	if initialDir != "" {
		if st, err := os.Stat(initialDir); err == nil && st.IsDir() {
			initLine = fmt.Sprintf("$dlg.SelectedPath = '%s'", escapePS(initialDir))
		}
	}
	script := fmt.Sprintf(`Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.FolderBrowserDialog
$dlg.Description = '%s'
$dlg.UseDescriptionForTitle = $true
%s
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.SelectedPath
}`, escapePS(title), initLine)

	return runPSDialog(script)
}

func saveFileWindows(title, defaultName, filter, initialDir string) (string, error) {
	initLine := ""
	if initialDir != "" {
		if st, err := os.Stat(initialDir); err == nil && st.IsDir() {
			initLine = fmt.Sprintf("$dlg.InitialDirectory = '%s'", escapePS(initialDir))
		}
	}
	script := fmt.Sprintf(`Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.SaveFileDialog
$dlg.Title = '%s'
$dlg.Filter = '%s'
$dlg.DefaultExt = 'md'
$dlg.AddExtension = $true
$dlg.OverwritePrompt = $true
$dlg.FileName = '%s'
%s
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) {
    Write-Output $dlg.FileName
}`, escapePS(title), escapePS(filter), escapePS(defaultName), initLine)

	return runPSDialog(script)
}

func detectLinuxDialogTool() string {
	if os.Getenv("DISPLAY") == "" && os.Getenv("WAYLAND_DISPLAY") == "" {
		return ""
	}
	desktop := strings.ToLower(os.Getenv("XDG_CURRENT_DESKTOP"))
	if strings.Contains(desktop, "kde") {
		if _, err := exec.LookPath("kdialog"); err == nil {
			return "kdialog"
		}
	}
	if _, err := exec.LookPath("zenity"); err == nil {
		return "zenity"
	}
	if _, err := exec.LookPath("kdialog"); err == nil {
		return "kdialog"
	}
	return ""
}

func pickFilesLinux(title, pattern, initialDir string, multi bool) ([]string, error) {
	tool := detectLinuxDialogTool()
	if tool == "" {
		return nil, fmt.Errorf("dialog GUI tidak tersedia (install 'zenity' atau 'kdialog', atau drag & drop/ketik path langsung)")
	}

	var args []string
	if tool == "kdialog" {
		start := "."
		if initialDir != "" {
			start = initialDir
		}
		args = []string{"--getopenfilename", start, fmt.Sprintf("Files (%s)|All Files (*)", pattern), "--title", title}
		if multi {
			args = append(args, "--multiple", "--separate-output")
		}
	} else {
		args = []string{"--file-selection", "--title=" + title, fmt.Sprintf("--file-filter=Supported (%s) | %s", pattern, pattern), "--file-filter=All Files | *"}
		if multi {
			args = append(args, "--multiple", "--separator=\n")
		}
		if initialDir != "" {
			args = append(args, "--filename="+filepath.Clean(initialDir)+"/")
		}
	}

	cmd := exec.Command(tool, args...)
	var out bytes.Buffer
	cmd.Stdout = &out
	if err := cmd.Run(); err != nil {
		if exitErr, ok := err.(*exec.ExitError); ok && (exitErr.ExitCode() == 1 || exitErr.ExitCode() == 5) {
			return nil, nil
		}
		return nil, err
	}

	var paths []string
	for _, line := range strings.Split(strings.TrimSpace(out.String()), "\n") {
		p := strings.TrimSpace(line)
		if p != "" {
			paths = append(paths, p)
		}
	}
	return paths, nil
}

func pickFolderLinux(title, initialDir string) (string, error) {
	tool := detectLinuxDialogTool()
	if tool == "" {
		return "", fmt.Errorf("dialog GUI tidak tersedia (install 'zenity' atau 'kdialog', atau drag & drop/ketik path langsung)")
	}

	var args []string
	if tool == "kdialog" {
		start := "."
		if initialDir != "" {
			start = initialDir
		}
		args = []string{"--getexistingdirectory", start, "--title", title}
	} else {
		args = []string{"--file-selection", "--directory", "--title=" + title}
		if initialDir != "" {
			args = append(args, "--filename="+filepath.Clean(initialDir)+"/")
		}
	}

	cmd := exec.Command(tool, args...)
	var out bytes.Buffer
	cmd.Stdout = &out
	if err := cmd.Run(); err != nil {
		if exitErr, ok := err.(*exec.ExitError); ok && (exitErr.ExitCode() == 1 || exitErr.ExitCode() == 5) {
			return "", nil
		}
		return "", err
	}
	return strings.TrimSpace(out.String()), nil
}

func saveFileLinux(title, defaultName, initialDir string) (string, error) {
	tool := detectLinuxDialogTool()
	if tool == "" {
		return "", fmt.Errorf("dialog GUI tidak tersedia (install 'zenity' atau 'kdialog')")
	}

	startTarget := defaultName
	if initialDir != "" {
		startTarget = filepath.Join(initialDir, defaultName)
	}

	var args []string
	if tool == "kdialog" {
		args = []string{"--getsavefilename", startTarget, "Markdown Files (*.md);;All Files (*)", "--title", title}
	} else {
		args = []string{"--file-selection", "--save", "--confirm-overwrite", "--title=" + title, "--filename=" + startTarget, "--file-filter=Markdown Files (*.md) | *.md", "--file-filter=All Files | *"}
	}

	cmd := exec.Command(tool, args...)
	var out bytes.Buffer
	cmd.Stdout = &out
	if err := cmd.Run(); err != nil {
		if exitErr, ok := err.(*exec.ExitError); ok && (exitErr.ExitCode() == 1 || exitErr.ExitCode() == 5) {
			return "", nil
		}
		return "", err
	}
	return strings.TrimSpace(out.String()), nil
}
