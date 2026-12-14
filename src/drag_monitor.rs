use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, PostMessageW, SetWindowsHookExW, UnhookWindowsHookEx, HHOOK, WH_MOUSE_LL,
    WM_APP, WM_LBUTTONUP, WM_MOUSEMOVE,
};

pub const WM_APP_CHECK_DRAG_HOVER: u32 = WM_APP + 2;
pub const WM_APP_DRAG_ENDED: u32 = WM_APP + 3;

static TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
static INTERNAL_DRAG: AtomicBool = AtomicBool::new(false);
static LAST_POST_MS: AtomicU64 = AtomicU64::new(0);

pub struct DragMonitor {
    hook: HHOOK,
}

impl DragMonitor {
    pub fn start(hwnd: HWND) -> Option<Self> {
        TARGET_HWND.store(hwnd.0 as isize, Ordering::SeqCst);
        let hook = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), None, 0) }
            .ok()?;
        Some(Self { hook })
    }
}

impl Drop for DragMonitor {
    fn drop(&mut self) {
        if !self.hook.is_invalid() {
            unsafe {
                let _ = UnhookWindowsHookEx(self.hook);
            }
        }
    }
}

pub fn set_internal_drag(active: bool) {
    INTERNAL_DRAG.store(active, Ordering::SeqCst);
}

pub fn is_internal_drag() -> bool {
    INTERNAL_DRAG.load(Ordering::Relaxed)
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && !INTERNAL_DRAG.load(Ordering::Relaxed) {
        let msg = wparam.0 as u32;
        let hwnd_raw = TARGET_HWND.load(Ordering::Relaxed);
        if hwnd_raw != 0 {
            let hwnd = HWND(hwnd_raw as *mut _);
            if msg == WM_MOUSEMOVE {
                let lmb_down = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                if lmb_down {
                    let now = GetTickCount64();
                    let prev = LAST_POST_MS.load(Ordering::Relaxed);
                    if now.saturating_sub(prev) >= 35 {
                        LAST_POST_MS.store(now, Ordering::Relaxed);
                        let _ = PostMessageW(hwnd, WM_APP_CHECK_DRAG_HOVER, WPARAM(0), LPARAM(0));
                    }
                }
            } else if msg == WM_LBUTTONUP {
                let _ = PostMessageW(hwnd, WM_APP_DRAG_ENDED, WPARAM(0), LPARAM(0));
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}
