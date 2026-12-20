use std::process::Command;
use std::thread;
use std::time::Duration;

use crate::ui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhenDoneAction {
    DoNothing,
    Shutdown,
    Sleep,
    Hibernate,
    LockSystem,
    LogOff,
    Quit,
}

impl WhenDoneAction {
    pub fn from_choice(choice: &str) -> Self {
        match choice.trim().to_ascii_lowercase().as_str() {
            "2" | "shutdown" => Self::Shutdown,
            "3" | "sleep" | "suspend" => Self::Sleep,
            "4" | "hibernate" => Self::Hibernate,
            "5" | "lock" | "lock system" => Self::LockSystem,
            "6" | "logoff" | "log off" | "logout" => Self::LogOff,
            "7" | "quit" | "exit" | "keluar" => Self::Quit,
            _ => Self::DoNothing,
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::DoNothing => "Do nothing",
            Self::Shutdown => "Shutdown",
            Self::Sleep => "Sleep",
            Self::Hibernate => "Hibernate",
            Self::LockSystem => "Lock System",
            Self::LogOff => "Log off",
            Self::Quit => "Quit JinwooDescriptions",
        }
    }
}

/// Menjalankan aksi "When Done" setelah seluruh antrean selesai.
/// Mengembalikan `true` jika aplikasi harus keluar (`Quit`).
pub fn execute_when_done(action: WhenDoneAction) -> bool {
    match action {
        WhenDoneAction::DoNothing => false,
        WhenDoneAction::Quit => {
            ui::print_info("When Done: Menutup aplikasi JinwooDescriptions...");
            true
        }
        WhenDoneAction::LockSystem => {
            ui::print_warning("When Done: Mengunci sistem dalam 2 detik...");
            thread::sleep(Duration::from_secs(2));
            run_lock_system();
            false
        }
        WhenDoneAction::Sleep => {
            ui::print_warning("When Done: Mengaktifkan mode Sleep dalam 5 detik...");
            thread::sleep(Duration::from_secs(5));
            run_sleep();
            false
        }
        WhenDoneAction::Hibernate => {
            ui::print_warning("When Done: Mengaktifkan mode Hibernate dalam 5 detik...");
            thread::sleep(Duration::from_secs(5));
            run_hibernate();
            false
        }
        WhenDoneAction::LogOff => {
            ui::print_warning("When Done: Melakukan Log off dalam 5 detik...");
            thread::sleep(Duration::from_secs(5));
            run_log_off();
            false
        }
        WhenDoneAction::Shutdown => {
            ui::print_warning("When Done: Mematikan perangkat (Shutdown) dalam 5 detik...");
            thread::sleep(Duration::from_secs(5));
            run_shutdown();
            true
        }
    }
}

#[cfg(windows)]
fn run_shutdown() {
    let res = Command::new("shutdown")
        .args(["/s", "/t", "5", "/c", "JinwooDescriptions selesai."])
        .status();
    if let Err(e) = res {
        ui::print_error(&format!("Gagal menjalankan Shutdown: {e}"));
    }
}

#[cfg(not(windows))]
fn run_shutdown() {
    let ok = Command::new("systemctl")
        .arg("poweroff")
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        if let Err(e) = Command::new("shutdown").args(["-h", "now"]).status() {
            ui::print_error(&format!("Gagal menjalankan Shutdown: {e}"));
        }
    }
}

#[cfg(windows)]
fn run_sleep() {
    let ps_ok = Command::new("powershell")
        .args([
            "-NoProfile",
            "-Command",
            "Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Application]::SetSuspendState([System.Windows.Forms.PowerState]::Suspend, $false, $false)",
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);

    if !ps_ok {
        if let Err(e) = Command::new("rundll32.exe")
            .args(["powrprof.dll,SetSuspendState", "0,1,0"])
            .status()
        {
            ui::print_error(&format!("Gagal masuk mode Sleep: {e}"));
        }
    }
}

#[cfg(not(windows))]
fn run_sleep() {
    if let Err(e) = Command::new("systemctl").arg("suspend").status() {
        ui::print_error(&format!("Gagal masuk mode Sleep: {e}"));
    }
}

#[cfg(windows)]
fn run_hibernate() {
    if let Err(e) = Command::new("shutdown").arg("/h").status() {
        ui::print_error(&format!("Gagal masuk mode Hibernate: {e}"));
    }
}

#[cfg(not(windows))]
fn run_hibernate() {
    if let Err(e) = Command::new("systemctl").arg("hibernate").status() {
        ui::print_error(&format!("Gagal masuk mode Hibernate: {e}"));
    }
}

#[cfg(windows)]
fn run_lock_system() {
    if let Err(e) = Command::new("rundll32.exe")
        .arg("user32.dll,LockWorkStation")
        .status()
    {
        ui::print_error(&format!("Gagal mengunci sistem: {e}"));
    }
}

#[cfg(not(windows))]
fn run_lock_system() {
    let ok = Command::new("loginctl")
        .arg("lock-session")
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        if let Err(e) = Command::new("xdg-screensaver").arg("lock").status() {
            ui::print_error(&format!("Gagal mengunci sistem: {e}"));
        }
    }
}

#[cfg(windows)]
fn run_log_off() {
    if let Err(e) = Command::new("shutdown").arg("/l").status() {
        ui::print_error(&format!("Gagal Log off: {e}"));
    }
}

#[cfg(not(windows))]
fn run_log_off() {
    if let Ok(session_id) = std::env::var("XDG_SESSION_ID") {
        let trimmed = session_id.trim();
        if !trimmed.is_empty()
            && Command::new("loginctl")
                .args(["terminate-session", trimmed])
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        {
            return;
        }
    }
    if let Ok(user) = std::env::var("USER") {
        if let Err(e) = Command::new("loginctl")
            .args(["terminate-user", user.trim()])
            .status()
        {
            ui::print_error(&format!("Gagal Log off: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_when_done_choice_parsing() {
        assert_eq!(WhenDoneAction::from_choice(""), WhenDoneAction::DoNothing);
        assert_eq!(WhenDoneAction::from_choice("1"), WhenDoneAction::DoNothing);
        assert_eq!(WhenDoneAction::from_choice("2"), WhenDoneAction::Shutdown);
        assert_eq!(WhenDoneAction::from_choice("sleep"), WhenDoneAction::Sleep);
        assert_eq!(WhenDoneAction::from_choice("4"), WhenDoneAction::Hibernate);
        assert_eq!(WhenDoneAction::from_choice("5"), WhenDoneAction::LockSystem);
        assert_eq!(WhenDoneAction::from_choice("6"), WhenDoneAction::LogOff);
        assert_eq!(WhenDoneAction::from_choice("7"), WhenDoneAction::Quit);
    }
}
