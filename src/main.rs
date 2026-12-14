#![windows_subsystem = "windows"]

mod book;
mod drag_monitor;
mod ole_dnd;
mod tray;
mod ui;
mod vault;

use windows::core::PCWSTR;
use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows::Win32::System::Ole::OleInitialize;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);

        let mutex_name: Vec<u16> = "Local\\McChestSingleInstanceMutex\0".encode_utf16().collect();
        let _mutex = CreateMutexW(None, false, PCWSTR(mutex_name.as_ptr()));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }

        if OleInitialize(None).is_err() {
            return;
        }
    }

    let vault = match vault::Vault::load_or_init(None) {
        Ok(v) => v,
        Err(_) => return,
    };
    let book = match book::Book::load_or_init(None) {
        Ok(b) => b,
        Err(_) => return,
    };

    let _ = ui::window::create_and_run_window(vault, book);
}
