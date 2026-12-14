use crate::book::Book;
use crate::tray::load_chest_hicon;
use crate::ui::font;
use crate::ui::renderer::{blit_rgba, draw_text, fill_rect, point_in_rect, rgb};
use image::imageops::FilterType;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateRoundRectRgn, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint,
    SetDIBitsToDevice, SetWindowRgn, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, VK_CONTROL, VK_DELETE, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetWindowLongPtrW, IsWindowVisible, KillTimer,
    LoadCursorW, RegisterClassW, SendMessageW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, CS_DBLCLKS, GWLP_USERDATA, HTCAPTION, HWND_TOPMOST, IDC_ARROW,
    SWP_NOSIZE, SW_HIDE, SW_SHOW, WM_CHAR, WM_CREATE, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCLBUTTONDOWN, WM_PAINT, WM_TIMER, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const BOOK_W: i32 = 292;
pub const BOOK_PARCHMENT_H: i32 = 364;
pub const BOOK_H: i32 = BOOK_PARCHMENT_H;

const TEXT_X0: i32 = 34;
const TEXT_X1: i32 = BOOK_W - 34;
const TEXT_Y0: i32 = 46;
const TEXT_Y1: i32 = 306;
const LINE_H: i32 = 12;

const PREV_ARROW_RECT: (i32, i32, i32, i32) = (46, 316, 46, 26);
const NEXT_ARROW_RECT: (i32, i32, i32, i32) = (200, 316, 46, 26);
const CLEAR_BTN_RECT: (i32, i32, i32, i32) = (32, 18, 22, 22);
const DONE_BTN_RECT: (i32, i32, i32, i32) = (BOOK_W - 52, 19, 20, 20);

const CURSOR_TIMER_ID: usize = 2;

struct BookState {
    hwnd: HWND,
    book: Book,
    pixel_buf: Vec<u8>,
    bg_parchment: Vec<u8>,
    prev_sprite: Vec<u8>,
    prev_hl_sprite: Vec<u8>,
    next_sprite: Vec<u8>,
    next_hl_sprite: Vec<u8>,
    hover_prev: bool,
    hover_next: bool,
    hover_clear: bool,
    hover_done: bool,
    cursor_visible: bool,
}

pub fn create_book_window(book: Book) -> windows::core::Result<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        let class_name: Vec<u16> = "McChestBookWindow\0".encode_utf16().collect();

        let wc = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(book_wnd_proc),
            hInstance: hinst.into(),
            hIcon: load_chest_hicon(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        let bg_parchment = load_cropped_book_bg();
        let prev_sprite = load_sprite(include_bytes!("../../assets/gui/page_backward.png"), 46, 26);
        let prev_hl_sprite = load_sprite(
            include_bytes!("../../assets/gui/page_backward_highlighted.png"),
            46,
            26,
        );
        let next_sprite = load_sprite(include_bytes!("../../assets/gui/page_forward.png"), 46, 26);
        let next_hl_sprite = load_sprite(
            include_bytes!("../../assets/gui/page_forward_highlighted.png"),
            46,
            26,
        );

        let state = Box::new(BookState {
            hwnd: HWND::default(),
            book,
            pixel_buf: vec![0u8; (BOOK_W * BOOK_H * 4) as usize],
            bg_parchment,
            prev_sprite,
            prev_hl_sprite,
            next_sprite,
            next_hl_sprite,
            hover_prev: false,
            hover_next: false,
            hover_clear: false,
            hover_done: false,
            cursor_visible: true,
        });
        let state_ptr = Box::into_raw(state);

        let title: Vec<u16> = "Book and Quill\0".encode_utf16().collect();
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_POPUP,
            200,
            200,
            BOOK_W,
            BOOK_H,
            None,
            None,
            hinst,
            Some(state_ptr as *const _),
        )?;
        Ok(hwnd)
    }
}

pub unsafe fn show_or_toggle_book(hwnd: HWND, anchor_rect: Option<RECT>) {
    if hwnd.is_invalid() {
        return;
    }
    if IsWindowVisible(hwnd).as_bool() {
        let _ = SetForegroundWindow(hwnd);
        return;
    }

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let anchor = anchor_rect.unwrap_or(RECT {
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

    let mut x = anchor.left - BOOK_W - 10;
    if x < work.left + 8 {
        x = (anchor.left + anchor.right) / 2 - BOOK_W / 2;
    }
    x = x.clamp(work.left + 8, (work.right - BOOK_W - 8).max(work.left + 8));

    let mut y = (anchor.bottom - BOOK_H).clamp(work.top + 8, (work.bottom - BOOK_H - 8).max(work.top + 8));
    if y < work.top + 8 {
        y = work.top + 8;
    }

    let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetForegroundWindow(hwnd);
    let _ = SetTimer(hwnd, CURSOR_TIMER_ID, 500, None);
    let _ = InvalidateRect(hwnd, None, BOOL(0));
}

unsafe fn hide_book(st: &mut BookState) {
    let _ = KillTimer(st.hwnd, CURSOR_TIMER_ID);
    let _ = ShowWindow(st.hwnd, SW_HIDE);
}

unsafe extern "system" fn book_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        let cs = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW);
        let state_ptr = cs.lpCreateParams as *mut BookState;
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        if !state_ptr.is_null() {
            (*state_ptr).hwnd = hwnd;
        }
        let rgn = CreateRoundRectRgn(0, 0, BOOK_W + 1, BOOK_H + 1, 12, 12);
        let _ = SetWindowRgn(hwnd, rgn, true);
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BookState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_DESTROY => {
            let _ = KillTimer(hwnd, CURSOR_TIMER_ID);
            let _ = Box::from_raw(ptr);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == CURSOR_TIMER_ID {
                st.cursor_visible = !st.cursor_visible;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (px, py) = client_pt(lparam);
            let hp = st.book.current_page > 0 && point_in_rect(px, py, PREV_ARROW_RECT);
            let hn = point_in_rect(px, py, NEXT_ARROW_RECT);
            let hc = point_in_rect(px, py, CLEAR_BTN_RECT);
            let hd = point_in_rect(px, py, DONE_BTN_RECT);
            if hp != st.hover_prev
                || hn != st.hover_next
                || hc != st.hover_clear
                || hd != st.hover_done
            {
                st.hover_prev = hp;
                st.hover_next = hn;
                st.hover_clear = hc;
                st.hover_done = hd;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (px, py) = client_pt(lparam);
            let on_prev = st.book.current_page > 0 && point_in_rect(px, py, PREV_ARROW_RECT);
            let on_next = point_in_rect(px, py, NEXT_ARROW_RECT);
            let on_clear = point_in_rect(px, py, CLEAR_BTN_RECT);
            let on_done = point_in_rect(px, py, DONE_BTN_RECT);
            let in_text = px >= TEXT_X0 && px < TEXT_X1 && py >= TEXT_Y0 && py < TEXT_Y1;
            if !on_prev && !on_next && !on_clear && !on_done && !in_text {
                let _ = ReleaseCapture();
                let _ = SendMessageW(hwnd, WM_NCLBUTTONDOWN, WPARAM(HTCAPTION as usize), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (px, py) = client_pt(lparam);
            if st.book.current_page > 0 && point_in_rect(px, py, PREV_ARROW_RECT) {
                st.book.prev_page();
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if point_in_rect(px, py, NEXT_ARROW_RECT) {
                st.book.next_page();
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if point_in_rect(px, py, CLEAR_BTN_RECT) {
                st.book.clear_current_page();
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if point_in_rect(px, py, DONE_BTN_RECT) {
                hide_book(st);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if vk == VK_ESCAPE.0 {
                hide_book(st);
            } else if vk == VK_LEFT.0 {
                st.book.move_left();
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if vk == VK_RIGHT.0 {
                st.book.move_right();
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if vk == VK_DELETE.0 {
                st.book.delete_forward();
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if vk == VK_RETURN.0 {
                st.book.insert_char('\n');
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if ctrl && vk == b'V' as u16 {
                paste_text_to_book(st);
                st.cursor_visible = true;
                let _ = InvalidateRect(hwnd, None, BOOL(0));
            } else if ctrl && vk == b'C' as u16 {
                copy_book_page_to_clipboard(hwnd, st.book.current_text());
            }
            LRESULT(0)
        }
        WM_CHAR => {
            let ch_code = wparam.0 as u32;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if !ctrl {
                if ch_code == 8 {
                    st.book.backspace();
                    st.cursor_visible = true;
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                } else if let Some(ch) = char::from_u32(ch_code) {
                    if ch >= ' ' && ch <= '~' {
                        st.book.insert_char(ch);
                        st.cursor_visible = true;
                        let _ = InvalidateRect(hwnd, None, BOOL(0));
                    }
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            render_book(st);

            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: BOOK_W,
                    biHeight: -BOOK_H,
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
                BOOK_W as u32,
                BOOK_H as u32,
                0,
                0,
                0,
                BOOK_H as u32,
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

fn render_book(st: &mut BookState) {
    let buf = &mut st.pixel_buf;
    let w = BOOK_W;
    let h = BOOK_H;

    // 1. Official Minecraft book.png parchment (no black background)
    fill_rect(buf, w, h, 0, 0, w, h, rgb(0x52, 0x31, 0x1D));
    blit_rgba(buf, w, h, 0, 0, BOOK_W, BOOK_PARCHMENT_H, &st.bg_parchment, 255);

    // 2. Top bar inside parchment: Erase icon (top-left), Page X of Y (middle), Cross icon (top-right)
    draw_eraser_icon(buf, w, h, CLEAR_BTN_RECT.0, CLEAR_BTN_RECT.1, st.hover_clear);
    let page_hdr = format!("Page {} of {}", st.book.current_page + 1, st.book.pages.len());
    let hdr_w = font::text_width(&page_hdr, 1);
    draw_text(
        buf,
        w,
        h,
        (BOOK_W - hdr_w) / 2,
        25,
        &page_hdr,
        1,
        rgb(0x28, 0x20, 0x18),
        None,
    );
    draw_cross_icon(buf, w, h, DONE_BTN_RECT.0, DONE_BTN_RECT.1, st.hover_done);

    // 3. Word-wrapped parchment body + blinking cursor
    let max_line_w = TEXT_X1 - TEXT_X0;
    let text = st.book.current_text();
    let cursor_byte = st.book.cursor.min(text.len());
    let (lines, cursor_pos) = wrap_text_with_cursor(text, cursor_byte, max_line_w);

    for (idx, line) in lines.iter().enumerate() {
        let ly = TEXT_Y0 + (idx as i32) * LINE_H;
        if ly + LINE_H > TEXT_Y1 {
            break;
        }
        draw_text(buf, w, h, TEXT_X0, ly, line, 1, rgb(0x14, 0x14, 0x14), None);
    }

    if st.cursor_visible {
        let (cl, cx_off) = cursor_pos;
        let cy = TEXT_Y0 + (cl as i32) * LINE_H;
        if cy + LINE_H <= TEXT_Y1 {
            fill_rect(buf, w, h, TEXT_X0 + cx_off, cy - 1, 2, 10, rgb(0x14, 0x14, 0x14));
        }
    }

    // 4. Official page_backward / page_forward arrows
    if st.book.current_page > 0 {
        let sprite = if st.hover_prev {
            &st.prev_hl_sprite
        } else {
            &st.prev_sprite
        };
        blit_rgba(
            buf,
            w,
            h,
            PREV_ARROW_RECT.0,
            PREV_ARROW_RECT.1,
            PREV_ARROW_RECT.2,
            PREV_ARROW_RECT.3,
            sprite,
            255,
        );
    }
    let next_sprite = if st.hover_next {
        &st.next_hl_sprite
    } else {
        &st.next_sprite
    };
    blit_rgba(
        buf,
        w,
        h,
        NEXT_ARROW_RECT.0,
        NEXT_ARROW_RECT.1,
        NEXT_ARROW_RECT.2,
        NEXT_ARROW_RECT.3,
        next_sprite,
        255,
    );
}

fn draw_pixel_icon(buf: &mut [u8], bw: i32, bh: i32, x: i32, y: i32, rows: &[&str], hovered: bool) {
    let (outline, fill, shadow) = if hovered {
        // Matches page_forward_highlighted.png
        (rgb(0xCC, 0x22, 0x00), rgb(0xFF, 0x78, 0x44), rgb(0xE8, 0x50, 0x24))
    } else {
        // Matches page_forward.png
        (rgb(0xAD, 0x8D, 0x61), rgb(0xFF, 0xF5, 0xDA), rgb(0xEB, 0xD5, 0xA8))
    };
    for (r, row) in rows.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            let col = match ch {
                'O' => outline,
                'F' => fill,
                'S' => shadow,
                _ => continue,
            };
            fill_rect(buf, bw, bh, x + (c as i32) * 2, y + (r as i32) * 2, 2, 2, col);
        }
    }
}

fn draw_eraser_icon(buf: &mut [u8], bw: i32, bh: i32, x: i32, y: i32, hovered: bool) {
    const ERASER: &[&str] = &[
        ".....OOOO..",
        "....OFFFFO.",
        "...OFFFFFFO",
        "..OFFFFFFSO",
        ".OFFFFFFSO.",
        "OFFFFFFSO..",
        "OSSSSSSO...",
        "OSFFFFSO...",
        ".OSSSSO....",
        "..OOOO.....",
        "...........",
    ];
    draw_pixel_icon(buf, bw, bh, x, y, ERASER, hovered);
}

fn draw_cross_icon(buf: &mut [u8], bw: i32, bh: i32, x: i32, y: i32, hovered: bool) {
    const CROSS: &[&str] = &[
        ".OO....OO.",
        "OFFO..OFFO",
        "OFFFOOFFFO",
        ".OFFFFFFO.",
        "..OFFFFO..",
        "..OFFFFO..",
        ".OFFFFFFO.",
        "OFFFOOFFFO",
        "OFFO..OFFO",
        ".OO....OO.",
    ];
    draw_pixel_icon(buf, bw, bh, x, y, CROSS, hovered);
}

fn wrap_text_with_cursor(text: &str, cursor_byte: usize, max_w: i32) -> (Vec<String>, (usize, i32)) {
    let mut lines: Vec<String> = Vec::new();
    let mut cur_line = String::new();
    let mut cur_w = 0i32;
    let mut cursor_pos = (0usize, 0i32);
    let mut found_cursor = false;

    for (b_idx, ch) in text.char_indices() {
        if b_idx == cursor_byte {
            cursor_pos = (lines.len(), cur_w);
            found_cursor = true;
        }
        if ch == '\n' {
            lines.push(std::mem::take(&mut cur_line));
            cur_w = 0;
            continue;
        }
        let cw = font::glyph(ch).1;
        if cur_w + cw > max_w && !cur_line.is_empty() {
            // Try wrapping at last space if possible.
            if let Some(sp) = cur_line.rfind(' ') {
                let tail = cur_line[sp + 1..].to_string();
                cur_line.truncate(sp);
                lines.push(std::mem::take(&mut cur_line));
                cur_line = tail;
                cur_w = font::text_width(&cur_line, 1);
            } else {
                lines.push(std::mem::take(&mut cur_line));
                cur_w = 0;
            }
        }
        cur_line.push(ch);
        cur_w += cw;
    }

    if !found_cursor {
        cursor_pos = (lines.len(), cur_w);
    }
    lines.push(cur_line);
    (lines, cursor_pos)
}

fn load_cropped_book_bg() -> Vec<u8> {
    let bytes = include_bytes!("../../assets/gui/book.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        // In official 256x256 book.png, the book page is at (20, 0, 146, 182).
        let cropped = img.crop_imm(20, 0, 146, 182);
        cropped
            .resize_exact(BOOK_W as u32, BOOK_PARCHMENT_H as u32, FilterType::Nearest)
            .to_rgba8()
            .into_raw()
    } else {
        vec![240u8; (BOOK_W * BOOK_PARCHMENT_H * 4) as usize]
    }
}

fn load_sprite(bytes: &[u8], w: u32, h: u32) -> Vec<u8> {
    if let Ok(img) = image::load_from_memory(bytes) {
        img.resize_exact(w, h, FilterType::Nearest)
            .to_rgba8()
            .into_raw()
    } else {
        vec![0u8; (w * h * 4) as usize]
    }
}

fn client_pt(lparam: LPARAM) -> (i32, i32) {
    let x = (lparam.0 & 0xFFFF) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
    (x, y)
}

unsafe fn paste_text_to_book(st: &mut BookState) {
    if OpenClipboard(st.hwnd).is_err() {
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
            st.book.insert_str(&t);
        }
        return;
    }
    let _ = CloseClipboard();
}

unsafe fn copy_book_page_to_clipboard(hwnd: HWND, text: &str) {
    if OpenClipboard(hwnd).is_err() {
        return;
    }
    let _ = EmptyClipboard();
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    wide.push(0);
    if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) {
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
