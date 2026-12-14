use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconGetRect, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD,
    NIM_DELETE, NOTIFYICONDATAW, NOTIFYICONIDENTIFIER,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, LoadImageW, SetForegroundWindow,
    TrackPopupMenu, HICON, IMAGE_ICON, LR_DEFAULTSIZE, LR_SHARED, MF_CHECKED, MF_SEPARATOR,
    MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_RIGHTALIGN, WM_APP,
};

pub const WM_APP_TRAY: u32 = WM_APP + 1;
pub const TRAY_ICON_ID: u32 = 1001;

pub const MENU_OPEN: usize = 2001;
pub const MENU_OPEN_BOOK: usize = 2005;
pub const MENU_OPEN_VAULT: usize = 2002;
pub const MENU_AUTOSTART: usize = 2003;
pub const MENU_QUIT: usize = 2004;

pub fn load_chest_hicon() -> HICON {
    unsafe {
        let hinst = GetModuleHandleW(None).unwrap_or_default();
        // winres embeds the application icon at resource ID 1.
        if let Ok(handle) = LoadImageW(
            hinst,
            PCWSTR(1 as *const u16),
            IMAGE_ICON,
            0,
            0,
            LR_DEFAULTSIZE | LR_SHARED,
        ) {
            return HICON(handle.0);
        }
    }
    HICON::default()
}

pub fn add_tray_icon(hwnd: HWND) -> bool {
    let mut nid = NOTIFYICONDATAW::default();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_APP_TRAY;
    nid.hIcon = load_chest_hicon();

    let tip = "Minecraft Chest — Click to open, drag files here to store";
    let wide: Vec<u16> = tip.encode_utf16().collect();
    let len = wide.len().min(nid.szTip.len() - 1);
    nid.szTip[..len].copy_from_slice(&wide[..len]);
    nid.szTip[len] = 0;

    unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() }
}

pub fn remove_tray_icon(hwnd: HWND) {
    let mut nid = NOTIFYICONDATAW::default();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ICON_ID;
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

pub fn get_tray_icon_rect(hwnd: HWND) -> Option<RECT> {
    let mut nii = NOTIFYICONIDENTIFIER::default();
    nii.cbSize = std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32;
    nii.hWnd = hwnd;
    nii.uID = TRAY_ICON_ID;
    unsafe { Shell_NotifyIconGetRect(&nii).ok() }
}

pub fn show_tray_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else {
            return;
        };

        let open_txt: Vec<u16> = "Open Chest\0".encode_utf16().collect();
        let book_txt: Vec<u16> = "Open Notebook\0".encode_utf16().collect();
        let vault_txt: Vec<u16> = "Open Vault Folder\0".encode_utf16().collect();
        let auto_txt: Vec<u16> = "Start with Windows\0".encode_utf16().collect();
        let quit_txt: Vec<u16> = "Quit\0".encode_utf16().collect();

        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN, PCWSTR(open_txt.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN_BOOK, PCWSTR(book_txt.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN_VAULT, PCWSTR(vault_txt.as_ptr()));
        let auto_flag = if is_autostart_enabled() {
            MF_STRING | MF_CHECKED
        } else {
            MF_STRING | MF_UNCHECKED
        };
        let _ = AppendMenuW(menu, auto_flag, MENU_AUTOSTART, PCWSTR(auto_txt.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, PCWSTR(quit_txt.as_ptr()));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            menu,
            TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(menu);
    }
}

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const APP_VALUE: &str = "McChest\0";

pub fn is_autostart_enabled() -> bool {
    let key_w: Vec<u16> = RUN_KEY.encode_utf16().collect();
    let val_w: Vec<u16> = APP_VALUE.encode_utf16().collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(key_w.as_ptr()), 0, KEY_READ, &mut hkey).is_err()
        {
            return false;
        }
        let exists = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            None,
            None,
            None,
        )
        .is_ok();
        let _ = RegCloseKey(hkey);
        exists
    }
}

pub fn set_autostart(enabled: bool) {
    let key_w: Vec<u16> = RUN_KEY.encode_utf16().collect();
    let val_w: Vec<u16> = APP_VALUE.encode_utf16().collect();
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(key_w.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }
        if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let cmd = format!("\"{}\"\0", exe.to_string_lossy());
                let cmd_w: Vec<u16> = cmd.encode_utf16().collect();
                let bytes = std::slice::from_raw_parts(
                    cmd_w.as_ptr() as *const u8,
                    cmd_w.len() * std::mem::size_of::<u16>(),
                );
                let _ = RegSetValueExW(hkey, PCWSTR(val_w.as_ptr()), 0, REG_SZ, Some(bytes));
            }
        } else {
            let _ = RegDeleteValueW(hkey, PCWSTR(val_w.as_ptr()));
        }
        let _ = RegCloseKey(hkey);
    }
}

pub fn handle_menu_command(hwnd: HWND, id: usize, vault_dir: &std::path::Path) -> bool {
    match id {
        MENU_OPEN => {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd,
                    WM_APP + 10,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            true
        }
        MENU_OPEN_BOOK => {
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    hwnd,
                    WM_APP + 11,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            true
        }
        MENU_OPEN_VAULT => {
            let _ = std::process::Command::new("explorer.exe")
                .arg(vault_dir)
                .spawn();
            true
        }
        MENU_AUTOSTART => {
            let cur = is_autostart_enabled();
            set_autostart(!cur);
            true
        }
        MENU_QUIT => {
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
            }
            true
        }
        _ => false,
    }
}

#[allow(dead_code)]
fn _unused(_: PWSTR) {}
