use std::path::{Path, PathBuf};

use anyhow::Result;

#[cfg(windows)]
mod imp {
    use std::ffi::{OsStr, OsString};
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use std::ptr;

    use anyhow::{anyhow, Result};
    use winapi::ctypes::c_void;
    use winapi::shared::minwindef::DWORD;
    use winapi::shared::windef::HWND;
    use winapi::shared::winerror::{ERROR_CANCELLED, RPC_E_CHANGED_MODE, SUCCEEDED};
    use winapi::shared::wtypesbase::CLSCTX_INPROC_SERVER;
    use winapi::um::combaseapi::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize};
    use winapi::um::objbase::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
    use winapi::um::shobjidl::{
        IFileDialog, IFileOpenDialog, FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
        FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
    };
    use winapi::um::shobjidl_core::{
        CLSID_FileOpenDialog, IShellItem, IShellItemArray, SHCreateItemFromParsingName,
        SIGDN_FILESYSPATH,
    };
    use winapi::um::shtypes::COMDLG_FILTERSPEC;
    use winapi::um::unknwnbase::IUnknown;
    use winapi::um::wincon::GetConsoleWindow;
    use winapi::um::winnt::{HRESULT, LPWSTR};
    use winapi::um::winuser::IsWindowVisible;
    use winapi::Interface;

    const HRESULT_CANCELLED: HRESULT = (0x8007_0000u32 | ERROR_CANCELLED) as HRESULT;

    struct ComGuard {
        should_uninit: bool,
    }

    impl ComGuard {
        fn init() -> Result<Self> {
            unsafe {
                let hr = CoInitializeEx(
                    ptr::null_mut(),
                    COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
                );
                if SUCCEEDED(hr) {
                    Ok(Self {
                        should_uninit: true,
                    })
                } else if hr == RPC_E_CHANGED_MODE {
                    Ok(Self {
                        should_uninit: false,
                    })
                } else {
                    Err(anyhow!("gagal menginisialisasi Windows COM (0x{hr:08X})"))
                }
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe { CoUninitialize() };
            }
        }
    }

    struct ComPtr<T>(*mut T);

    impl<T> ComPtr<T> {
        fn null() -> Self {
            Self(ptr::null_mut())
        }
    }

    impl<T> Drop for ComPtr<T> {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    (*(self.0 as *mut IUnknown)).Release();
                }
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(Some(0)).collect()
    }

    fn path_to_wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(Some(0)).collect()
    }

    fn owner_hwnd() -> HWND {
        unsafe {
            let cw = GetConsoleWindow();
            if !cw.is_null() && IsWindowVisible(cw) != 0 {
                cw
            } else {
                ptr::null_mut()
            }
        }
    }

    unsafe fn shell_item_to_path(item: *mut IShellItem) -> Result<PathBuf> {
        let mut psz: LPWSTR = ptr::null_mut();
        let hr = (*item).GetDisplayName(SIGDN_FILESYSPATH, &mut psz);
        if !SUCCEEDED(hr) || psz.is_null() {
            return Err(anyhow!(
                "gagal mengambil path dari dialog Windows (0x{hr:08X})"
            ));
        }

        let mut len = 0usize;
        while *psz.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(psz, len);
        let os_str = OsString::from_wide(slice);
        CoTaskMemFree(psz as *mut c_void);
        Ok(PathBuf::from(os_str))
    }

    unsafe fn set_initial_folder(dlg: *mut IFileDialog, initial_dir: Option<&Path>) {
        let Some(dir) = initial_dir else {
            return;
        };
        if !dir.is_dir() {
            return;
        }
        let wide = path_to_wide(dir);
        let mut folder_item: ComPtr<IShellItem> = ComPtr::null();
        let hr = SHCreateItemFromParsingName(
            wide.as_ptr(),
            ptr::null_mut(),
            &IShellItem::uuidof(),
            &mut folder_item.0 as *mut *mut IShellItem as *mut *mut c_void,
        );
        if SUCCEEDED(hr) && !folder_item.0.is_null() {
            let _ = (*dlg).SetFolder(folder_item.0);
        }
    }

    unsafe fn set_file_filters(dlg: *mut IFileDialog, filters: &[(&str, &str)]) {
        if filters.is_empty() {
            return;
        }
        let buffers: Vec<(Vec<u16>, Vec<u16>)> = filters
            .iter()
            .map(|(name, spec)| (to_wide(name), to_wide(spec)))
            .collect();
        let specs: Vec<COMDLG_FILTERSPEC> = buffers
            .iter()
            .map(|(n, s)| COMDLG_FILTERSPEC {
                pszName: n.as_ptr(),
                pszSpec: s.as_ptr(),
            })
            .collect();
        let _ = (*dlg).SetFileTypes(specs.len() as DWORD, specs.as_ptr());
    }

    pub fn pick_video_files(initial_dir: Option<&Path>) -> Result<Option<Vec<PathBuf>>> {
        let _com = ComGuard::init()?;
        unsafe {
            let mut open_dlg: ComPtr<IFileOpenDialog> = ComPtr::null();
            let hr = CoCreateInstance(
                &CLSID_FileOpenDialog,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IFileOpenDialog::uuidof(),
                &mut open_dlg.0 as *mut *mut IFileOpenDialog as *mut *mut c_void,
            );
            if !SUCCEEDED(hr) || open_dlg.0.is_null() {
                return Err(anyhow!(
                    "gagal membuka Windows Open File Dialog (0x{hr:08X})"
                ));
            }

            let dlg = open_dlg.0 as *mut IFileDialog;
            let mut opts: DWORD = 0;
            let _ = (*dlg).GetOptions(&mut opts);
            let _ = (*dlg).SetOptions(
                opts | FOS_FORCEFILESYSTEM
                    | FOS_FILEMUSTEXIST
                    | FOS_PATHMUSTEXIST
                    | FOS_ALLOWMULTISELECT
                    | FOS_NOCHANGEDIR,
            );

            let title = to_wide("Pilih File Video (.mkv) - JinwooDescriptions");
            let _ = (*dlg).SetTitle(title.as_ptr());
            set_file_filters(
                dlg,
                &[
                    ("MKV Video (*.mkv)", "*.mkv"),
                    ("All Files (*.*)", "*.*"),
                ],
            );
            set_initial_folder(dlg, initial_dir);

            let show_hr = (*dlg).Show(owner_hwnd());
            if show_hr == HRESULT_CANCELLED {
                return Ok(None);
            }
            if !SUCCEEDED(show_hr) {
                return Err(anyhow!("Windows Open File Dialog gagal (0x{show_hr:08X})"));
            }

            let mut results: ComPtr<IShellItemArray> = ComPtr::null();
            let res_hr = (*open_dlg.0).GetResults(&mut results.0);
            if !SUCCEEDED(res_hr) || results.0.is_null() {
                return Err(anyhow!("gagal membaca file terpilih (0x{res_hr:08X})"));
            }

            let mut count: DWORD = 0;
            let _ = (*results.0).GetCount(&mut count);
            let mut paths = Vec::with_capacity(count as usize);
            for idx in 0..count {
                let mut item: ComPtr<IShellItem> = ComPtr::null();
                if SUCCEEDED((*results.0).GetItemAt(idx, &mut item.0)) && !item.0.is_null() {
                    if let Ok(path) = shell_item_to_path(item.0) {
                        paths.push(path);
                    }
                }
            }

            if paths.is_empty() {
                Ok(None)
            } else {
                Ok(Some(paths))
            }
        }
    }

    pub fn pick_folders(
        initial_dir: Option<&Path>,
        title_str: &str,
        allow_multi: bool,
    ) -> Result<Option<Vec<PathBuf>>> {
        let _com = ComGuard::init()?;
        unsafe {
            let mut open_dlg: ComPtr<IFileOpenDialog> = ComPtr::null();
            let hr = CoCreateInstance(
                &CLSID_FileOpenDialog,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IFileOpenDialog::uuidof(),
                &mut open_dlg.0 as *mut *mut IFileOpenDialog as *mut *mut c_void,
            );
            if !SUCCEEDED(hr) || open_dlg.0.is_null() {
                return Err(anyhow!("gagal membuka Windows Folder Dialog (0x{hr:08X})"));
            }

            let dlg = open_dlg.0 as *mut IFileDialog;
            let mut opts: DWORD = 0;
            let _ = (*dlg).GetOptions(&mut opts);
            let mut final_opts =
                opts | FOS_FORCEFILESYSTEM | FOS_PICKFOLDERS | FOS_PATHMUSTEXIST | FOS_NOCHANGEDIR;
            if allow_multi {
                final_opts |= FOS_ALLOWMULTISELECT;
            }
            let _ = (*dlg).SetOptions(final_opts);

            let title = to_wide(title_str);
            let _ = (*dlg).SetTitle(title.as_ptr());
            set_initial_folder(dlg, initial_dir);

            let show_hr = (*dlg).Show(owner_hwnd());
            if show_hr == HRESULT_CANCELLED {
                return Ok(None);
            }
            if !SUCCEEDED(show_hr) {
                return Err(anyhow!("Windows Folder Dialog gagal (0x{show_hr:08X})"));
            }

            if allow_multi {
                let mut results: ComPtr<IShellItemArray> = ComPtr::null();
                let res_hr = (*open_dlg.0).GetResults(&mut results.0);
                if !SUCCEEDED(res_hr) || results.0.is_null() {
                    return Err(anyhow!("gagal membaca folder terpilih (0x{res_hr:08X})"));
                }

                let mut count: DWORD = 0;
                let _ = (*results.0).GetCount(&mut count);
                let mut paths = Vec::with_capacity(count as usize);
                for idx in 0..count {
                    let mut item: ComPtr<IShellItem> = ComPtr::null();
                    if SUCCEEDED((*results.0).GetItemAt(idx, &mut item.0)) && !item.0.is_null() {
                        if let Ok(path) = shell_item_to_path(item.0) {
                            paths.push(path);
                        }
                    }
                }

                if paths.is_empty() {
                    Ok(None)
                } else {
                    Ok(Some(paths))
                }
            } else {
                let mut item: ComPtr<IShellItem> = ComPtr::null();
                let res_hr = (*dlg).GetResult(&mut item.0);
                if !SUCCEEDED(res_hr) || item.0.is_null() {
                    return Err(anyhow!("gagal membaca folder terpilih (0x{res_hr:08X})"));
                }
                Ok(Some(vec![shell_item_to_path(item.0)?]))
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use anyhow::{anyhow, Result};
    use std::env;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    fn command_exists(name: &str) -> bool {
        let Some(paths) = env::var_os("PATH") else {
            return false;
        };
        env::split_paths(&paths).any(|dir| dir.join(name).is_file())
    }

    fn detect_linux_dialog_tool() -> Option<&'static str> {
        let has_display = env::var_os("DISPLAY").map(|v| !v.is_empty()).unwrap_or(false)
            || env::var_os("WAYLAND_DISPLAY")
                .map(|v| !v.is_empty())
                .unwrap_or(false);
        if !has_display {
            return None;
        }

        let desktop = env::var("XDG_CURRENT_DESKTOP")
            .unwrap_or_default()
            .to_ascii_lowercase();
        if desktop.contains("kde") && command_exists("kdialog") {
            return Some("kdialog");
        }
        if command_exists("zenity") {
            return Some("zenity");
        }
        if command_exists("kdialog") {
            return Some("kdialog");
        }
        None
    }

    fn require_dialog_tool() -> Result<&'static str> {
        detect_linux_dialog_tool().ok_or_else(|| {
            anyhow!(
                "Dialog file GUI Linux tidak tersedia (pastikan 'zenity' atau 'kdialog' terpasang di lingkungan desktop, atau langsung drag & drop / ketik path di terminal)"
            )
        })
    }

    fn initial_dir_arg(initial_dir: Option<&Path>) -> Option<PathBuf> {
        initial_dir.filter(|p| p.is_dir()).map(|p| p.to_path_buf())
    }

    pub fn pick_video_files(initial_dir: Option<&Path>) -> Result<Option<Vec<PathBuf>>> {
        let tool = require_dialog_tool()?;
        let mut cmd = Command::new(tool);

        if tool == "kdialog" {
            let start = initial_dir_arg(initial_dir)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| ".".to_string());
            cmd.args([
                "--getopenfilename",
                &start,
                "MKV Video (*.mkv);;All Files (*)",
                "--multiple",
                "--separate-output",
                "--title",
                "Pilih File Video (.mkv) - JinwooDescriptions",
            ]);
        } else {
            cmd.args([
                "--file-selection",
                "--multiple",
                "--separator=\n",
                "--title=Pilih File Video (.mkv) - JinwooDescriptions",
                "--file-filter=MKV Video (*.mkv) | *.mkv *.MKV",
                "--file-filter=All Files | *",
            ]);
            if let Some(dir) = initial_dir_arg(initial_dir) {
                cmd.arg(format!("--filename={}/", dir.display()));
            }
        }

        let output = cmd.output()?;
        if !output.status.success() {
            let code = output.status.code().unwrap_or(-1);
            if code == 1 || code == 5 {
                return Ok(None);
            }
            let err_txt = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!(
                "Dialog {tool} gagal (kode {code}): {}",
                err_txt.trim()
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let paths: Vec<PathBuf> = stdout
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect();

        if paths.is_empty() {
            Ok(None)
        } else {
            Ok(Some(paths))
        }
    }

    pub fn pick_folders(
        initial_dir: Option<&Path>,
        title_str: &str,
        allow_multi: bool,
    ) -> Result<Option<Vec<PathBuf>>> {
        let tool = require_dialog_tool()?;
        let mut cmd = Command::new(tool);

        if tool == "kdialog" {
            let start = initial_dir_arg(initial_dir)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| ".".to_string());
            cmd.args(["--getexistingdirectory", &start, "--title", title_str]);
        } else {
            cmd.args([
                "--file-selection",
                "--directory",
                &format!("--title={title_str}"),
            ]);
            if allow_multi {
                cmd.args(["--multiple", "--separator=\n"]);
            }
            if let Some(dir) = initial_dir_arg(initial_dir) {
                cmd.arg(format!("--filename={}/", dir.display()));
            }
        }

        let output = cmd.output()?;
        if !output.status.success() {
            let code = output.status.code().unwrap_or(-1);
            if code == 1 || code == 5 {
                return Ok(None);
            }
            let err_txt = String::from_utf8_lossy(&output.stderr);
            return Err(anyhow!(
                "Dialog {tool} gagal (kode {code}): {}",
                err_txt.trim()
            ));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let paths: Vec<PathBuf> = stdout
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(PathBuf::from)
            .collect();

        if paths.is_empty() {
            Ok(None)
        } else {
            Ok(Some(paths))
        }
    }
}

pub fn pick_video_files(initial_dir: Option<&Path>) -> Result<Option<Vec<PathBuf>>> {
    imp::pick_video_files(initial_dir)
}

pub fn pick_folders(initial_dir: Option<&Path>) -> Result<Option<Vec<PathBuf>>> {
    imp::pick_folders(
        initial_dir,
        "Pilih Folder / Multi-Folder Video (.mkv) - JinwooDescriptions",
        true,
    )
}

pub fn pick_output_folder(initial_dir: Option<&Path>) -> Result<Option<PathBuf>> {
    Ok(imp::pick_folders(
        initial_dir,
        "Pilih Folder Penyimpanan Output (.md) - JinwooDescriptions",
        false,
    )?
    .and_then(|v| v.into_iter().next()))
}
