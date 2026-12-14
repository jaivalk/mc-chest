use crate::book::Book;
use crate::drag_monitor::{DragMonitor, WM_APP_CHECK_DRAG_HOVER, WM_APP_DRAG_ENDED};
use crate::ole_dnd::{
    dib_bytes_to_png, start_drag_out, ChestDropTarget, DropPayload, DropQueue,
    WM_APP_DRAG_OVER_STATE, WM_APP_DROP_RECEIVED,
};
use crate::tray::{
    add_tray_icon, get_tray_icon_rect, handle_menu_command, load_chest_hicon, remove_tray_icon,
    show_tray_menu, WM_APP_TRAY,
};
use crate::ui::book_window::{create_book_window, show_or_toggle_book};
use crate::ui::font;
use crate::ui::renderer::{
    book_btn_rect, point_in_rect, render, slot_at_point, ChestUiState, CLOSE_BTN_RECT,
    GRID_PAD_X, NEXT_BTN_RECT, PREV_BTN_RECT, SLOTS_PER_PAGE, WIN_H, WIN_W,
};
use crate::vault::Vault;
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, SetDIBitsToDevice,
    UpdateWindow, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    IDropTarget, RegisterDragDrop, RevokeDragDrop, CF_DIB, CF_HDROP, CF_UNICODETEXT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_LBUTTON,
};
use windows::Win32::UI::Shell::{DragQueryFileW, ShellExecuteW, DROPFILES, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, GetCursorPos,
    GetWindowLongPtrW, IsWindowVisible, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassW,
    SendMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TrackPopupMenu, CS_DBLCLKS, GWLP_USERDATA, HTCAPTION, HWND_TOPMOST, IDC_ARROW, MF_SEPARATOR,
    MF_STRING, SWP_NOACTIVATE, SWP_NOSIZE, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_TOPALIGN, WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CHAR, WM_CREATE, WM_DESTROY,
    WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCLBUTTONDOWN,
    WM_PAINT, WM_RBUTTONUP, WM_TIMER, WNDCLASSW, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_APP_OPEN_CHEST: u32 = WM_APP + 10;
const WM_APP_OPEN_BOOK: u32 = WM_APP + 11;
const MARQUEE_TIMER_ID: usize = 1;

const SLOT_MENU_OPEN: usize = 3001;
const SLOT_MENU_COPY: usize = 3002;
const SLOT_MENU_REVEAL: usize = 3003;
const SLOT_MENU_DELETE: usize = 3004;

struct AppState {
    hwnd: HWND,
    book_hwnd: HWND,
    vault: Vault,
    ui: ChestUiState,
    pixel_buf: Vec<u8>,
    drop_queue: DropQueue,
    _drag_monitor: Option<DragMonitor>,
    opened_by_hover: bool,
    in_modal_menu: bool,
    last_deactivated_ms: u64,
    drag_candidate: Option<(i32, i32, usize, u64)>,
}

pub fn create_and_run_window(vault: Vault, book: Book) -> windows::core::Result<()> {
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        let class_name: Vec<u16> = "McChestWindow\0".encode_utf16().collect();

        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinst.into(),
            hIcon: load_chest_hicon(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let book_hwnd = create_book_window(book).unwrap_or_default();

        let drop_queue: DropQueue = Rc::new(RefCell::new(Vec::new()));
        let state = Box::new(AppState {
            hwnd: HWND::default(),
            book_hwnd,
            vault,
            ui: ChestUiState::new(),
            pixel_buf: vec![0u8; (WIN_W * WIN_H * 4) as usize],
            drop_queue: drop_queue.clone(),
            _drag_monitor: None,
            opened_by_hover: false,
            in_modal_menu: false,
            last_deactivated_ms: 0,
            drag_candidate: None,
        });
        let state_ptr = Box::into_raw(state);

        let title: Vec<u16> = "Minecraft Chest\0".encode_utf16().collect();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            100,
            100,
            WIN_W,
            WIN_H,
            None,
            None,
            hinst,
            Some(state_ptr as *const _),
        )?;

        let drop_target: IDropTarget = ChestDropTarget::new(hwnd, drop_queue).into();
        let _ = RegisterDragDrop(hwnd, &drop_target);

        let mut msg = windows::Win32::UI::WindowsAndMessaging::MSG::default();
        while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
            windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
        }

        let _ = RevokeDragDrop(hwnd);
        let _ = Box::from_raw(state_ptr);
        Ok(())
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        let state_ptr = cs.lpCreateParams as *mut AppState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        if !state_ptr.is_null() {
            let st = &mut *state_ptr;
            st.hwnd = hwnd;
            add_tray_icon(hwnd);
            st._drag_monitor = DragMonitor::start(hwnd);
        }
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_DESTROY => {
            remove_tray_icon(hwnd);
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_APP_TRAY => {
            let event = (lparam.0 & 0xFFFF) as u32;
            if event == WM_LBUTTONUP {
                let now = windows::Win32::System::SystemInformation::GetTickCount64();
                if !IsWindowVisible(hwnd).as_bool()
                    && now.saturating_sub(st.last_deactivated_ms) < 250
                {
                    // Clicking the tray icon deactivated & hid the open chest just milliseconds ago;
                    // keep it closed instead of immediately reopening it.
                    st.last_deactivated_ms = 0;
                } else {
                    toggle_chest_window(st, false);
                }
            } else if event == WM_RBUTTONUP {
                st.in_modal_menu = true;
                show_tray_menu(hwnd);
                st.in_modal_menu = false;
            }
            LRESULT(0)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            if handle_menu_command(hwnd, id, &st.vault.vault_dir) {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_APP_OPEN_CHEST => {
            show_chest_window(st, false);
            LRESULT(0)
        }
        WM_APP_OPEN_BOOK => {
            show_or_toggle_book(st.book_hwnd, get_tray_icon_rect(hwnd));
            LRESULT(0)
        }
        WM_APP_CHECK_DRAG_HOVER => {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt).is_ok() {
                if let Some(rc) = get_tray_icon_rect(hwnd) {
                    let expanded = RECT {
                        left: rc.left - 8,
                        top: rc.top - 12,
                        right: rc.right + 8,
                        bottom: rc.bottom + 4,
                    };
                    if pt.x >= expanded.left
                        && pt.x <= expanded.right
                        && pt.y >= expanded.top
                        && pt.y <= expanded.bottom
                        && !IsWindowVisible(hwnd).as_bool()
                    {
                        show_chest_window(st, true);
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_DRAG_ENDED => {
            if st.opened_by_hover && IsWindowVisible(hwnd).as_bool() && !st.ui.is_drag_over {
                // Give OLE Drop a tiny moment; if cursor isn't over window, hide it.
                let mut pt = POINT::default();
                if GetCursorPos(&mut pt).is_ok() {
                    let mut wrc = RECT::default();
                    let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wrc);
                    if pt.x < wrc.left || pt.x > wrc.right || pt.y < wrc.top || pt.y > wrc.bottom {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        st.opened_by_hover = false;
                    }
                }
            }
            LRESULT(0)
        }
        WM_APP_DRAG_OVER_STATE => {
            st.ui.is_drag_over = wparam.0 != 0;
            redraw(st);
            LRESULT(0)
        }
        WM_APP_DROP_RECEIVED => {
            let payloads: Vec<DropPayload> = st.drop_queue.borrow_mut().drain(..).collect();
            for p in payloads {
                match p {
                    DropPayload::Files { paths, drop_pt } => {
                        let target = slot_at_point(drop_pt.0, drop_pt.1)
                            .map(|s| st.ui.page * SLOTS_PER_PAGE + s);
                        st.vault.add_paths(&paths, target);
                    }
                    DropPayload::Text { text, drop_pt } => {
                        let target = slot_at_point(drop_pt.0, drop_pt.1)
                            .map(|s| st.ui.page * SLOTS_PER_PAGE + s);
                        st.vault.add_text_or_url(&text, target);
                    }
                    DropPayload::PngBytes { bytes, drop_pt } => {
                        let target = slot_at_point(drop_pt.0, drop_pt.1)
                            .map(|s| st.ui.page * SLOTS_PER_PAGE + s);
                        st.vault.add_png_bytes(&bytes, "image", target);
                    }
                }
            }
            st.ui.is_drag_over = false;
            st.opened_by_hover = false;
            st.ui.clamp_page(st.vault.max_slot());
            redraw(st);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            let active = (wparam.0 & 0xFFFF) as u32;
            let activated_hwnd = HWND(lparam.0 as *mut _);
            let book_open =
                activated_hwnd == st.book_hwnd || IsWindowVisible(st.book_hwnd).as_bool();
            if active == WA_INACTIVE && !st.in_modal_menu && !st.ui.is_drag_over && !book_open {
                let _ = ReleaseCapture();
                let _ = KillTimer(hwnd, MARQUEE_TIMER_ID);
                st.drag_candidate = None;
                st.ui.held_item = None;
                st.ui.hovered_slot = None;
                st.ui.marquee_px = 0;
                if IsWindowVisible(hwnd).as_bool() {
                    st.last_deactivated_ms =
                        windows::Win32::System::SystemInformation::GetTickCount64();
                }
                let _ = ShowWindow(hwnd, SW_HIDE);
                st.opened_by_hover = false;
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == MARQUEE_TIMER_ID {
                st.ui.marquee_px = st.ui.marquee_px.wrapping_add(2);
                redraw(st);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (px, py) = client_pt(lparam);
            if let Some((sx, sy, g_slot, item_id)) = st.drag_candidate {
                let lmb = (GetKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                if lmb && ((px - sx).abs() > 4 || (py - sy).abs() > 4) {
                    st.drag_candidate = None;
                    st.ui.held_item = Some((g_slot, item_id, px, py));
                    SetCapture(hwnd);
                }
            }

            if let Some((from_g_slot, _item_id, _, _)) = st.ui.held_item {
                let lmb = (GetKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
                if !lmb {
                    let _ = ReleaseCapture();
                    st.ui.held_item = None;
                    redraw(st);
                    return LRESULT(0);
                }
                // If cursor leaves the chest window, hand off to Windows OLE DoDragDrop!
                if px < 0 || px >= WIN_W || py < 0 || py >= WIN_H {
                    let _ = ReleaseCapture();
                    st.ui.held_item = None;
                    redraw(st);
                    let _ = UpdateWindow(hwnd);
                    if let Some(item) = st.vault.item_at_slot(from_g_slot).cloned() {
                        let (drag_ids, drag_paths, drag_text): (Vec<u64>, Vec<PathBuf>, Option<String>) =
                            if st.ui.selected_ids.contains(&item.id) && st.ui.selected_ids.len() > 1 {
                                let (ids, paths) = st
                                    .vault
                                    .items
                                    .iter()
                                    .filter(|it| st.ui.selected_ids.contains(&it.id))
                                    .map(|it| (it.id, st.vault.item_abs_path(it)))
                                    .unzip();
                                (ids, paths, None)
                            } else {
                                let txt = item_text_content(&st.vault, &item);
                                (vec![item.id], vec![st.vault.item_abs_path(&item)], txt)
                            };
                        st.in_modal_menu = true;
                        let moved = start_drag_out(drag_paths, drag_text);
                        st.in_modal_menu = false;
                        if moved {
                            for id in drag_ids {
                                st.vault.remove_item(id);
                                st.ui.selected_ids.remove(&id);
                            }
                            st.ui.clamp_page(st.vault.max_slot());
                        }
                    }
                    redraw(st);
                    return LRESULT(0);
                }

                st.ui.held_item = Some((from_g_slot, _item_id, px, py));
                st.ui.hovered_slot = slot_at_point(px, py);
                redraw(st);
                return LRESULT(0);
            }

            let hovered = slot_at_point(px, py);
            let total_pages = st.ui.total_pages(st.vault.max_slot());
            let hovered_book = point_in_rect(px, py, book_btn_rect(total_pages));
            if hovered != st.ui.hovered_slot || hovered_book != st.ui.hovered_book_btn {
                st.ui.hovered_slot = hovered;
                st.ui.hovered_book_btn = hovered_book;
                st.ui.marquee_px = 0;
                update_marquee_timer(st);
                redraw(st);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (px, py) = client_pt(lparam);
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            let total_pages = st.ui.total_pages(st.vault.max_slot());
            if let Some(slot) = slot_at_point(px, py) {
                let g = st.ui.page * SLOTS_PER_PAGE + slot;
                if let Some(item) = st.vault.item_at_slot(g) {
                    if ctrl {
                        let id = item.id;
                        if !st.ui.selected_ids.remove(&id) {
                            st.ui.selected_ids.insert(id);
                        }
                        redraw(st);
                    } else {
                        st.drag_candidate = Some((px, py, g, item.id));
                    }
                } else if !ctrl && !st.ui.selected_ids.is_empty() {
                    st.ui.selected_ids.clear();
                    redraw(st);
                }
            } else if !point_in_rect(px, py, CLOSE_BTN_RECT)
                && !point_in_rect(px, py, book_btn_rect(total_pages))
                && !(total_pages > 1
                    && (point_in_rect(px, py, PREV_BTN_RECT)
                        || point_in_rect(px, py, NEXT_BTN_RECT)))
            {
                let _ = ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let was_candidate = st.drag_candidate.take();
            let (px, py) = client_pt(lparam);
            if let Some((from_g_slot, _, _, _)) = st.ui.held_item.take() {
                let _ = ReleaseCapture();
                if let Some(target_in_page) = slot_at_point(px, py) {
                    let to_g_slot = st.ui.page * SLOTS_PER_PAGE + target_in_page;
                    st.vault.move_or_swap_slot(from_g_slot, to_g_slot);
                }
                redraw(st);
                return LRESULT(0);
            }
            if was_candidate.is_some() && !st.ui.selected_ids.is_empty() {
                st.ui.selected_ids.clear();
                redraw(st);
            }
            let total_pages = st.ui.total_pages(st.vault.max_slot());
            if point_in_rect(px, py, CLOSE_BTN_RECT) {
                let _ = ShowWindow(hwnd, SW_HIDE);
                st.opened_by_hover = false;
            } else if point_in_rect(px, py, book_btn_rect(total_pages)) {
                let mut wrc = RECT::default();
                let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut wrc);
                show_or_toggle_book(st.book_hwnd, Some(wrc));
            } else if total_pages > 1 && point_in_rect(px, py, PREV_BTN_RECT) {
                if st.ui.page > 0 {
                    st.ui.page -= 1;
                    redraw(st);
                }
            } else if total_pages > 1 && point_in_rect(px, py, NEXT_BTN_RECT) {
                let max_p = total_pages.saturating_sub(1);
                if st.ui.page < max_p {
                    st.ui.page += 1;
                    redraw(st);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDBLCLK => {
            let (px, py) = client_pt(lparam);
            if let Some(slot) = slot_at_point(px, py) {
                let g = st.ui.page * SLOTS_PER_PAGE + slot;
                if let Some(item) = st.vault.item_at_slot(g) {
                    if item.kind == crate::vault::ItemKind::Url {
                        if let Some(ref url) = item.inline_content {
                            open_with_default(std::path::Path::new(url));
                            return LRESULT(0);
                        }
                    }
                    let abs = st.vault.item_abs_path(item);
                    open_with_default(&abs);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (px, py) = client_pt(lparam);
            if let Some(slot) = slot_at_point(px, py) {
                let g = st.ui.page * SLOTS_PER_PAGE + slot;
                if let Some(item) = st.vault.item_at_slot(g).cloned() {
                    let multi =
                        st.ui.selected_ids.contains(&item.id) && st.ui.selected_ids.len() > 1;
                    st.in_modal_menu = true;
                    let action = show_slot_menu(hwnd);
                    st.in_modal_menu = false;
                    match action {
                        SLOT_MENU_OPEN => {
                            if item.kind == crate::vault::ItemKind::Url {
                                if let Some(ref url) = item.inline_content {
                                    open_with_default(std::path::Path::new(url));
                                    return LRESULT(0);
                                }
                            }
                            let abs = st.vault.item_abs_path(&item);
                            open_with_default(&abs);
                        }
                        SLOT_MENU_COPY => {
                            if multi {
                                let paths: Vec<PathBuf> = st
                                    .vault
                                    .items
                                    .iter()
                                    .filter(|it| st.ui.selected_ids.contains(&it.id))
                                    .map(|it| st.vault.item_abs_path(it))
                                    .collect();
                                copy_paths_to_clipboard(hwnd, &paths);
                            } else if let Some(txt) = item_text_content(&st.vault, &item) {
                                copy_text_to_clipboard(hwnd, &txt);
                            } else {
                                let abs = st.vault.item_abs_path(&item);
                                copy_paths_to_clipboard(hwnd, &[abs]);
                            }
                        }
                        SLOT_MENU_REVEAL => {
                            let abs = st.vault.item_abs_path(&item);
                            let arg = format!("/select,\"{}\"", abs.to_string_lossy());
                            let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
                        }
                        SLOT_MENU_DELETE => {
                            if multi {
                                let ids: Vec<u64> = st.ui.selected_ids.drain().collect();
                                for id in ids {
                                    st.vault.remove_item(id);
                                }
                            } else {
                                st.ui.selected_ids.remove(&item.id);
                                st.vault.remove_item(item.id);
                            }
                            st.ui.clamp_page(st.vault.max_slot());
                            redraw(st);
                        }
                        _ => {}
                    }
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if vk == VK_ESCAPE.0 {
                if !st.ui.selected_ids.is_empty() {
                    st.ui.selected_ids.clear();
                    redraw(st);
                } else if !st.ui.search_query.is_empty() {
                    st.ui.search_query.clear();
                    redraw(st);
                } else {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    st.opened_by_hover = false;
                }
            } else if vk == VK_DELETE.0 {
                if !st.ui.selected_ids.is_empty() {
                    let ids: Vec<u64> = st.ui.selected_ids.drain().collect();
                    for id in ids {
                        st.vault.remove_item(id);
                    }
                    st.ui.clamp_page(st.vault.max_slot());
                    redraw(st);
                } else if let Some(slot) = st.ui.hovered_slot {
                    let g = st.ui.page * SLOTS_PER_PAGE + slot;
                    if let Some(item) = st.vault.item_at_slot(g) {
                        let id = item.id;
                        st.vault.remove_item(id);
                        st.ui.clamp_page(st.vault.max_slot());
                        redraw(st);
                    }
                }
            } else if ctrl && vk == b'V' as u16 {
                paste_from_clipboard(st);
                st.ui.clamp_page(st.vault.max_slot());
                redraw(st);
            } else if ctrl && vk == b'C' as u16 {
                if st.ui.selected_ids.len() > 1 {
                    let paths: Vec<PathBuf> = st
                        .vault
                        .items
                        .iter()
                        .filter(|it| st.ui.selected_ids.contains(&it.id))
                        .map(|it| st.vault.item_abs_path(it))
                        .collect();
                    copy_paths_to_clipboard(hwnd, &paths);
                } else if let Some(&single_id) = st.ui.selected_ids.iter().next() {
                    if let Some(item) = st.vault.items.iter().find(|it| it.id == single_id) {
                        if let Some(txt) = item_text_content(&st.vault, item) {
                            copy_text_to_clipboard(hwnd, &txt);
                        } else {
                            let abs = st.vault.item_abs_path(item);
                            copy_paths_to_clipboard(hwnd, &[abs]);
                        }
                    }
                } else if let Some(slot) = st.ui.hovered_slot {
                    let g = st.ui.page * SLOTS_PER_PAGE + slot;
                    if let Some(item) = st.vault.item_at_slot(g) {
                        if let Some(txt) = item_text_content(&st.vault, item) {
                            copy_text_to_clipboard(hwnd, &txt);
                        } else {
                            let abs = st.vault.item_abs_path(item);
                            copy_paths_to_clipboard(hwnd, &[abs]);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let ch_code = wparam.0 as u32;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if !ctrl {
                if ch_code == 8 {
                    // Backspace
                    st.ui.search_query.pop();
                    redraw(st);
                } else if let Some(ch) = char::from_u32(ch_code) {
                    if ch >= ' ' && ch <= '~' && st.ui.search_query.len() < 32 {
                        st.ui.search_query.push(ch);
                        redraw(st);
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            render(&mut st.pixel_buf, &mut st.vault, &st.ui);

            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: WIN_W,
                    biHeight: -WIN_H, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            SetDIBitsToDevice(
                hdc,
                0,
                0,
                WIN_W as u32,
                WIN_H as u32,
                0,
                0,
                0,
                WIN_H as u32,
                st.pixel_buf.as_ptr() as *const _,
                &bi,
                DIB_RGB_COLORS,
            );
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn client_pt(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

unsafe fn redraw(st: &AppState) {
    let _ = InvalidateRect(st.hwnd, None, BOOL(0));
}

unsafe fn update_marquee_timer(st: &AppState) {
    let footer_max_w = WIN_W - GRID_PAD_X * 2;
    let needs_marquee = st
        .ui
        .hovered_slot
        .and_then(|s| st.vault.item_at_slot(st.ui.page * SLOTS_PER_PAGE + s))
        .map(|it| font::text_width(&it.name, 1) > footer_max_w)
        .unwrap_or(false);

    if needs_marquee {
        let _ = SetTimer(st.hwnd, MARQUEE_TIMER_ID, 45, None);
    } else {
        let _ = KillTimer(st.hwnd, MARQUEE_TIMER_ID);
    }
}

unsafe fn toggle_chest_window(st: &mut AppState, by_hover: bool) {
    if IsWindowVisible(st.hwnd).as_bool() {
        let _ = ShowWindow(st.hwnd, SW_HIDE);
        st.opened_by_hover = false;
    } else {
        show_chest_window(st, by_hover);
    }
}

unsafe fn show_chest_window(st: &mut AppState, by_hover: bool) {
    st.opened_by_hover = by_hover;
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);

    let anchor = get_tray_icon_rect(st.hwnd).unwrap_or(RECT {
        left: pt.x - 16,
        top: pt.y - 16,
        right: pt.x + 16,
        bottom: pt.y + 16,
    });

    let hmon = MonitorFromPoint(
        POINT {
            x: (anchor.left + anchor.right) / 2,
            y: (anchor.top + anchor.bottom) / 2,
        },
        MONITOR_DEFAULTTONEAREST,
    );
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let _ = GetMonitorInfoW(hmon, &mut mi);
    let work = mi.rcWork;

    let mut x = (anchor.left + anchor.right) / 2 - WIN_W / 2;
    x = x.clamp(work.left + 8, (work.right - WIN_W - 8).max(work.left + 8));

    // When opened via drag-hover, overlap the cursor slightly so Explorer's DoDragDrop
    // immediately hits our IDropTarget window without requiring extra mouse movement.
    let mut y = if by_hover {
        pt.y - WIN_H + 16
    } else {
        anchor.top - WIN_H - 8
    };
    if y < work.top + 8 {
        y = anchor.bottom + 8;
    }
    if y + WIN_H > mi.rcMonitor.bottom && !by_hover {
        y = work.bottom - WIN_H - 8;
    }

    let flags = if by_hover {
        SWP_NOSIZE | SWP_NOACTIVATE
    } else {
        SWP_NOSIZE
    };
    let _ = SetWindowPos(st.hwnd, HWND_TOPMOST, x, y, 0, 0, flags);
    let _ = ShowWindow(
        st.hwnd,
        if by_hover {
            SW_SHOWNOACTIVATE
        } else {
            SW_SHOW
        },
    );
    if !by_hover {
        let _ = SetForegroundWindow(st.hwnd);
    }
    redraw(st);
}

unsafe fn open_with_default(path: &std::path::Path) {
    let op: Vec<u16> = "open\0".encode_utf16().collect();
    use std::os::windows::ffi::OsStrExt;
    let mut target: Vec<u16> = path.as_os_str().encode_wide().collect();
    target.push(0);
    ShellExecuteW(
        None,
        PCWSTR(op.as_ptr()),
        PCWSTR(target.as_ptr()),
        PCWSTR::null(),
        PCWSTR::null(),
        SW_SHOW,
    );
}

unsafe fn show_slot_menu(hwnd: HWND) -> usize {
    let Ok(menu) = CreatePopupMenu() else {
        return 0;
    };
    let t_open: Vec<u16> = "Open\0".encode_utf16().collect();
    let t_copy: Vec<u16> = "Copy File (Ctrl+C)\0".encode_utf16().collect();
    let t_rev: Vec<u16> = "Reveal in Explorer\0".encode_utf16().collect();
    let t_del: Vec<u16> = "Remove from Chest (Del)\0".encode_utf16().collect();

    let _ = AppendMenuW(menu, MF_STRING, SLOT_MENU_OPEN, PCWSTR(t_open.as_ptr()));
    let _ = AppendMenuW(menu, MF_STRING, SLOT_MENU_COPY, PCWSTR(t_copy.as_ptr()));
    let _ = AppendMenuW(menu, MF_STRING, SLOT_MENU_REVEAL, PCWSTR(t_rev.as_ptr()));
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, SLOT_MENU_DELETE, PCWSTR(t_del.as_ptr()));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(menu);
    cmd.0 as usize
}

fn item_text_content(vault: &Vault, item: &crate::vault::ChestItem) -> Option<String> {
    if let Some(ref txt) = item.inline_content {
        return Some(txt.clone());
    }
    if item.kind == crate::vault::ItemKind::Text {
        let abs = vault.item_abs_path(item);
        return std::fs::read_to_string(abs).ok();
    }
    if item.kind == crate::vault::ItemKind::Url {
        return Some(item.name.clone());
    }
    None
}

unsafe fn copy_text_to_clipboard(hwnd: HWND, text: &str) {
    if OpenClipboard(hwnd).is_err() {
        return;
    }
    let _ = EmptyClipboard();
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    let total = wide.len() * 2;
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total) {
        let ptr = GlobalLock(hmem) as *mut u16;
        if !ptr.is_null() {
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
            let _ = SetClipboardData(
                CF_UNICODETEXT.0 as u32,
                windows::Win32::Foundation::HANDLE(hmem.0),
            );
        }
    }
    let _ = CloseClipboard();
}

unsafe fn copy_paths_to_clipboard(hwnd: HWND, paths: &[PathBuf]) {
    if paths.is_empty() || OpenClipboard(hwnd).is_err() {
        return;
    }
    let _ = EmptyClipboard();

    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = Vec::new();
    for path in paths {
        wide.extend(path.as_os_str().encode_wide());
        wide.push(0);
    }
    wide.push(0);

    let df_size = std::mem::size_of::<DROPFILES>();
    let total = df_size + wide.len() * 2;
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total) {
        let ptr = GlobalLock(hmem) as *mut u8;
        if !ptr.is_null() {
            let df = ptr as *mut DROPFILES;
            (*df).pFiles = df_size as u32;
            (*df).pt = POINT { x: 0, y: 0 };
            (*df).fNC = BOOL(0);
            (*df).fWide = BOOL(1);
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.add(df_size) as *mut u16, wide.len());
            let _ = GlobalUnlock(hmem);
            let _ = SetClipboardData(CF_HDROP.0 as u32, windows::Win32::Foundation::HANDLE(hmem.0));
        }
    }
    let _ = CloseClipboard();
}

unsafe fn paste_from_clipboard(st: &mut AppState) {
    let target = st
        .ui
        .hovered_slot
        .map(|s| st.ui.page * SLOTS_PER_PAGE + s);
    if OpenClipboard(st.hwnd).is_err() {
        return;
    }
    if let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) {
        let hdrop = HDROP(h.0);
        let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, None);
        let mut paths = Vec::new();
        for i in 0..count {
            let len = DragQueryFileW(hdrop, i, None);
            if len > 0 {
                let mut buf = vec![0u16; (len + 1) as usize];
                let n = DragQueryFileW(hdrop, i, Some(&mut buf));
                if n > 0 {
                    paths.push(PathBuf::from(String::from_utf16_lossy(&buf[..n as usize])));
                }
            }
        }
        let _ = CloseClipboard();
        if !paths.is_empty() {
            st.vault.add_paths(&paths, target);
        }
        return;
    }

    if let Ok(h) = GetClipboardData(CF_DIB.0 as u32) {
        let hglobal = windows::Win32::Foundation::HGLOBAL(h.0);
        let size = GlobalSize(hglobal);
        let ptr = GlobalLock(hglobal) as *const u8;
        let bytes = if !ptr.is_null() && size > 0 {
            Some(std::slice::from_raw_parts(ptr, size).to_vec())
        } else {
            None
        };
        let _ = GlobalUnlock(hglobal);
        let _ = CloseClipboard();
        if let Some(dib) = bytes {
            if let Some(png) = dib_bytes_to_png(&dib) {
                st.vault.add_png_bytes(&png, "clipboard", target);
            }
        }
        return;
    }

    if let Ok(h) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
        let hglobal = windows::Win32::Foundation::HGLOBAL(h.0);
        let size = GlobalSize(hglobal);
        let ptr = GlobalLock(hglobal) as *const u8;
        let text = if !ptr.is_null() && size >= 2 {
            let slice = std::slice::from_raw_parts(ptr, size);
            let u16s: Vec<u16> = slice
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&w| w != 0)
                .collect();
            Some(String::from_utf16_lossy(&u16s))
        } else {
            None
        };
        let _ = GlobalUnlock(hglobal);
        let _ = CloseClipboard();
        if let Some(t) = text {
            st.vault.add_text_or_url(&t, target);
        }
        return;
    }

    let _ = CloseClipboard();
}
