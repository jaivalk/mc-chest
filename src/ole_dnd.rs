use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use windows::core::{implement, Result};
use windows::Win32::Foundation::{
    BOOL, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DV_E_FORMATETC, E_NOTIMPL, HWND, POINT, POINTL,
    S_FALSE, S_OK,
};
use windows::Win32::Graphics::Gdi::{ScreenToClient, BITMAPINFOHEADER};
use windows::Win32::System::Com::{
    IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumFORMATETC_Impl, DATADIR_GET,
    DVASPECT_CONTENT, FORMATETC, STGMEDIUM, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, CF_DIB, CF_HDROP,
    CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_DROP_RECEIVED: u32 = WM_APP + 4;
pub const WM_APP_DRAG_OVER_STATE: u32 = WM_APP + 5;

#[derive(Debug, Clone)]
pub enum DropPayload {
    Files {
        paths: Vec<PathBuf>,
        drop_pt: (i32, i32),
    },
    Text {
        text: String,
        drop_pt: (i32, i32),
    },
    PngBytes {
        bytes: Vec<u8>,
        drop_pt: (i32, i32),
    },
}

pub type DropQueue = Rc<RefCell<Vec<DropPayload>>>;

#[implement(IDropTarget)]
pub struct ChestDropTarget {
    hwnd: HWND,
    queue: DropQueue,
    cf_png: u32,
    last_supported: Cell<bool>,
}

impl ChestDropTarget {
    pub fn new(hwnd: HWND, queue: DropQueue) -> Self {
        let png_name: Vec<u16> = "PNG\0".encode_utf16().collect();
        let cf_png = unsafe { RegisterClipboardFormatW(windows::core::PCWSTR(png_name.as_ptr())) };
        Self {
            hwnd,
            queue,
            cf_png,
            last_supported: Cell::new(false),
        }
    }

    fn has_supported_format(&self, data_obj: Option<&IDataObject>) -> bool {
        let Some(obj) = data_obj else {
            return false;
        };
        let formats = [
            CF_HDROP.0,
            CF_UNICODETEXT.0,
            self.cf_png as u16,
            CF_DIB.0,
        ];
        for cf in formats {
            let fmt = FORMATETC {
                cfFormat: cf,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            };
            if unsafe { obj.QueryGetData(&fmt) }.is_ok() {
                return true;
            }
        }
        false
    }

    fn choose_effect(&self, key_state: MODIFIERKEYS_FLAGS, supported: bool) -> DROPEFFECT {
        if !supported {
            return DROPEFFECT_NONE;
        }
        if (key_state & MK_SHIFT) == MK_SHIFT {
            DROPEFFECT_MOVE
        } else {
            DROPEFFECT_COPY
        }
    }
}

impl IDropTarget_Impl for ChestDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Option<&IDataObject>,
        grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> Result<()> {
        let supported = !crate::drag_monitor::is_internal_drag() && self.has_supported_format(pdataobj);
        self.last_supported.set(supported);
        unsafe {
            *pdweffect = self.choose_effect(grfkeystate, supported);
            let _ = PostMessageW(
                self.hwnd,
                WM_APP_DRAG_OVER_STATE,
                windows::Win32::Foundation::WPARAM(if supported { 1 } else { 0 }),
                windows::Win32::Foundation::LPARAM(0),
            );
        }
        Ok(())
    }

    fn DragOver(
        &self,
        grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            *pdweffect = self.choose_effect(grfkeystate, self.last_supported.get());
        }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.last_supported.set(false);
        unsafe {
            let _ = PostMessageW(
                self.hwnd,
                WM_APP_DRAG_OVER_STATE,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            );
        }
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> Result<()> {
        unsafe {
            let _ = PostMessageW(
                self.hwnd,
                WM_APP_DRAG_OVER_STATE,
                windows::Win32::Foundation::WPARAM(0),
                windows::Win32::Foundation::LPARAM(0),
            );
        }

        let Some(obj) = pdataobj else {
            unsafe { *pdweffect = DROPEFFECT_NONE };
            return Ok(());
        };

        let mut cpt = POINT { x: pt.x, y: pt.y };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut cpt);
        }
        let drop_pt = (cpt.x, cpt.y);

        // 1. Try CF_HDROP (files & folders)
        if let Some(paths) = extract_hdrop(obj) {
            if !paths.is_empty() {
                self.queue
                    .borrow_mut()
                    .push(DropPayload::Files { paths, drop_pt });
                unsafe {
                    *pdweffect = DROPEFFECT_COPY;
                    let _ = PostMessageW(
                        self.hwnd,
                        WM_APP_DROP_RECEIVED,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
                return Ok(());
            }
        }

        // 2. Try PNG format
        if self.cf_png != 0 {
            if let Some(png) = extract_hglobal_bytes(obj, self.cf_png as u16) {
                self.queue.borrow_mut().push(DropPayload::PngBytes {
                    bytes: png,
                    drop_pt,
                });
                unsafe {
                    *pdweffect = DROPEFFECT_COPY;
                    let _ = PostMessageW(
                        self.hwnd,
                        WM_APP_DROP_RECEIVED,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
                return Ok(());
            }
        }

        // 3. Try CF_DIB (bitmap dragged from browser)
        if let Some(png) = extract_dib_as_png(obj) {
            self.queue.borrow_mut().push(DropPayload::PngBytes {
                bytes: png,
                drop_pt,
            });
            unsafe {
                *pdweffect = DROPEFFECT_COPY;
                let _ = PostMessageW(
                    self.hwnd,
                    WM_APP_DROP_RECEIVED,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
            return Ok(());
        }

        // 4. Try CF_UNICODETEXT (text / URL)
        if let Some(text) = extract_unicode_text(obj) {
            self.queue
                .borrow_mut()
                .push(DropPayload::Text { text, drop_pt });
            unsafe {
                *pdweffect = DROPEFFECT_COPY;
                let _ = PostMessageW(
                    self.hwnd,
                    WM_APP_DROP_RECEIVED,
                    windows::Win32::Foundation::WPARAM(0),
                    windows::Win32::Foundation::LPARAM(0),
                );
            }
            return Ok(());
        }

        unsafe { *pdweffect = DROPEFFECT_NONE };
        Ok(())
    }
}

fn extract_hdrop(obj: &IDataObject) -> Option<Vec<PathBuf>> {
    let fmt = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let mut medium = unsafe { obj.GetData(&fmt) }.ok()?;
    let hdrop = unsafe { HDROP(medium.u.hGlobal.0) };
    let count = unsafe { DragQueryFileW(hdrop, 0xFFFF_FFFF, None) };
    let mut paths = Vec::with_capacity(count as usize);
    for i in 0..count {
        let len = unsafe { DragQueryFileW(hdrop, i, None) };
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = unsafe { DragQueryFileW(hdrop, i, Some(&mut buf)) };
        if copied > 0 {
            let s = String::from_utf16_lossy(&buf[..copied as usize]);
            paths.push(PathBuf::from(s));
        }
    }
    unsafe { windows::Win32::System::Ole::ReleaseStgMedium(&mut medium) };
    Some(paths)
}

fn extract_hglobal_bytes(obj: &IDataObject, cf: u16) -> Option<Vec<u8>> {
    let fmt = FORMATETC {
        cfFormat: cf,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let mut medium = unsafe { obj.GetData(&fmt) }.ok()?;
    let hglobal = unsafe { medium.u.hGlobal };
    let size = unsafe { GlobalSize(hglobal) };
    let ptr = unsafe { GlobalLock(hglobal) };
    let out = if !ptr.is_null() && size > 0 {
        let slice = unsafe { std::slice::from_raw_parts(ptr as *const u8, size) };
        Some(slice.to_vec())
    } else {
        None
    };
    unsafe {
        let _ = GlobalUnlock(hglobal);
        windows::Win32::System::Ole::ReleaseStgMedium(&mut medium);
    }
    out
}

fn extract_unicode_text(obj: &IDataObject) -> Option<String> {
    let bytes = extract_hglobal_bytes(obj, CF_UNICODETEXT.0)?;
    let u16s: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&w| w != 0)
        .collect();
    let s = String::from_utf16_lossy(&u16s);
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

pub fn dib_bytes_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < std::mem::size_of::<BITMAPINFOHEADER>() {
        return None;
    }
    let hdr = unsafe { &*(dib.as_ptr() as *const BITMAPINFOHEADER) };
    let w = hdr.biWidth;
    let h = hdr.biHeight;
    if w <= 0 || h == 0 || (hdr.biBitCount != 24 && hdr.biBitCount != 32) {
        return None;
    }
    let abs_h = h.unsigned_abs() as u32;
    let abs_w = w as u32;
    let header_size = hdr.biSize as usize;
    if dib.len() <= header_size {
        return None;
    }
    let pixels = &dib[header_size..];
    let bpp = (hdr.biBitCount / 8) as usize;
    let stride = ((abs_w as usize * bpp + 3) / 4) * 4;
    if pixels.len() < stride * abs_h as usize {
        return None;
    }

    let mut rgba = vec![0u8; (abs_w * abs_h * 4) as usize];
    let top_down = h < 0;
    for y in 0..abs_h as usize {
        let src_y = if top_down { y } else { abs_h as usize - 1 - y };
        let row = &pixels[src_y * stride..src_y * stride + abs_w as usize * bpp];
        for x in 0..abs_w as usize {
            let b = row[x * bpp];
            let g = row[x * bpp + 1];
            let r = row[x * bpp + 2];
            let a = if bpp == 4 { row[x * bpp + 3] } else { 255 };
            let dst = (y * abs_w as usize + x) * 4;
            rgba[dst] = r;
            rgba[dst + 1] = g;
            rgba[dst + 2] = b;
            rgba[dst + 3] = if a == 0 && bpp == 4 { 255 } else { a };
        }
    }

    let img = image::RgbaImage::from_raw(abs_w, abs_h, rgba)?;
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut out, image::ImageFormat::Png)
        .ok()?;
    Some(out.into_inner())
}

fn extract_dib_as_png(obj: &IDataObject) -> Option<Vec<u8>> {
    let dib = extract_hglobal_bytes(obj, CF_DIB.0)?;
    dib_bytes_to_png(&dib)
}

// ============================================================================
// Drag-Out Support: IDropSource + IDataObject (CF_HDROP)
// ============================================================================

#[implement(IDropSource)]
struct ChestDropSource;

impl IDropSource_Impl for ChestDropSource_Impl {
    fn QueryContinueDrag(&self, fescape_pressed: BOOL, grfkeystate: MODIFIERKEYS_FLAGS) -> windows::core::HRESULT {
        if fescape_pressed.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if (grfkeystate & MK_LBUTTON) != MK_LBUTTON {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> windows::core::HRESULT {
        // Use standard Windows drag cursor feedback.
        windows::Win32::Foundation::DRAGDROP_S_USEDEFAULTCURSORS
    }
}

#[implement(IDataObject)]
struct ChestDataObject {
    paths: Vec<PathBuf>,
    text: Option<String>,
}

impl ChestDataObject {
    fn build_unicode_text_medium(&self, text: &str) -> Result<STGMEDIUM> {
        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let total_bytes = wide.len() * std::mem::size_of::<u16>();
        unsafe {
            let hglobal = GlobalAlloc(GMEM_MOVEABLE, total_bytes)?;
            let ptr = GlobalLock(hglobal) as *mut u16;
            if ptr.is_null() {
                return Err(DV_E_FORMATETC.into());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hglobal);

            let mut med = STGMEDIUM::default();
            med.tymed = TYMED_HGLOBAL.0 as u32;
            med.u.hGlobal = hglobal;
            Ok(med)
        }
    }

    fn build_hdrop_medium(&self) -> Result<STGMEDIUM> {
        let mut wide_paths: Vec<u16> = Vec::new();
        for p in &self.paths {
            use std::os::windows::ffi::OsStrExt;
            wide_paths.extend(p.as_os_str().encode_wide());
            wide_paths.push(0);
        }
        wide_paths.push(0); // double-null terminator

        let dropfiles_size = std::mem::size_of::<DROPFILES>();
        let total_bytes = dropfiles_size + wide_paths.len() * std::mem::size_of::<u16>();

        unsafe {
            let hglobal = GlobalAlloc(GMEM_MOVEABLE, total_bytes)?;
            let ptr = GlobalLock(hglobal) as *mut u8;
            if ptr.is_null() {
                return Err(DV_E_FORMATETC.into());
            }
            let df = ptr as *mut DROPFILES;
            (*df).pFiles = dropfiles_size as u32;
            (*df).pt = windows::Win32::Foundation::POINT { x: 0, y: 0 };
            (*df).fNC = BOOL(0);
            (*df).fWide = BOOL(1);

            let dst_u16 = ptr.add(dropfiles_size) as *mut u16;
            std::ptr::copy_nonoverlapping(wide_paths.as_ptr(), dst_u16, wide_paths.len());
            let _ = GlobalUnlock(hglobal);

            let mut med = STGMEDIUM::default();
            med.tymed = TYMED_HGLOBAL.0 as u32;
            med.u.hGlobal = hglobal;
            Ok(med)
        }
    }
}

impl IDataObject_Impl for ChestDataObject_Impl {
    fn GetData(&self, pformatetc: *const FORMATETC) -> Result<STGMEDIUM> {
        let fmt = unsafe { &*pformatetc };
        if (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
            if let Some(ref txt) = self.text {
                if fmt.cfFormat == CF_UNICODETEXT.0 {
                    return self.build_unicode_text_medium(txt);
                }
                return Err(DV_E_FORMATETC.into());
            }
            if fmt.cfFormat == CF_HDROP.0 {
                return self.build_hdrop_medium();
            }
        }
        Err(DV_E_FORMATETC.into())
    }

    fn GetDataHere(&self, _pformatetc: *const FORMATETC, _pmedium: *mut STGMEDIUM) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn QueryGetData(&self, pformatetc: *const FORMATETC) -> windows::core::HRESULT {
        let fmt = unsafe { &*pformatetc };
        if (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
            if self.text.is_some() {
                if fmt.cfFormat == CF_UNICODETEXT.0 {
                    return S_OK;
                }
            } else if fmt.cfFormat == CF_HDROP.0 {
                return S_OK;
            }
        }
        DV_E_FORMATETC
    }

    fn GetCanonicalFormatEtc(
        &self,
        _pformatectin: *const FORMATETC,
        pformatetcout: *mut FORMATETC,
    ) -> windows::core::HRESULT {
        unsafe {
            (*pformatetcout).ptd = std::ptr::null_mut();
        }
        S_FALSE
    }

    fn SetData(
        &self,
        _pformatetc: *const FORMATETC,
        _pmedium: *const STGMEDIUM,
        _frelease: BOOL,
    ) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumFormatEtc(&self, dwdirection: u32) -> Result<IEnumFORMATETC> {
        if dwdirection == DATADIR_GET.0 as u32 {
            let fmt = if self.text.is_some() {
                FORMATETC {
                    cfFormat: CF_UNICODETEXT.0,
                    ptd: std::ptr::null_mut(),
                    dwAspect: DVASPECT_CONTENT.0,
                    lindex: -1,
                    tymed: TYMED_HGLOBAL.0 as u32,
                }
            } else {
                FORMATETC {
                    cfFormat: CF_HDROP.0,
                    ptd: std::ptr::null_mut(),
                    dwAspect: DVASPECT_CONTENT.0,
                    lindex: -1,
                    tymed: TYMED_HGLOBAL.0 as u32,
                }
            };
            Ok(ChestEnumFormatEtc {
                formats: vec![fmt],
                index: Cell::new(0),
            }
            .into())
        } else {
            Err(E_NOTIMPL.into())
        }
    }

    fn DAdvise(
        &self,
        _pformatetc: *const FORMATETC,
        _advf: u32,
        _padvsink: Option<&windows::Win32::System::Com::IAdviseSink>,
    ) -> Result<u32> {
        Err(E_NOTIMPL.into())
    }

    fn DUnadvise(&self, _dwconnection: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn EnumDAdvise(&self) -> Result<windows::Win32::System::Com::IEnumSTATDATA> {
        Err(E_NOTIMPL.into())
    }
}

/// Starts a blocking OLE drag-out operation for the given file/folder paths (and optional text).
/// Returns `true` if the target completed a MOVE (or Shift was held).
pub fn start_drag_out(paths: Vec<PathBuf>, text: Option<String>) -> bool {
    let data_obj: IDataObject = ChestDataObject { paths, text }.into();
    let drop_src: IDropSource = ChestDropSource.into();
    let mut effect = DROPEFFECT_NONE;

    crate::drag_monitor::set_internal_drag(true);
    let hr = unsafe {
        DoDragDrop(
            &data_obj,
            &drop_src,
            DROPEFFECT_COPY | DROPEFFECT_MOVE,
            &mut effect,
        )
    };
    crate::drag_monitor::set_internal_drag(false);

    hr == DRAGDROP_S_DROP && effect == DROPEFFECT_MOVE
}

#[implement(IEnumFORMATETC)]
struct ChestEnumFormatEtc {
    formats: Vec<FORMATETC>,
    index: Cell<usize>,
}

impl IEnumFORMATETC_Impl for ChestEnumFormatEtc_Impl {
    fn Next(
        &self,
        celt: u32,
        rgelt: *mut FORMATETC,
        pceltfetched: *mut u32,
    ) -> windows::core::HRESULT {
        let mut fetched = 0u32;
        let mut idx = self.index.get();
        while fetched < celt && idx < self.formats.len() {
            unsafe {
                *rgelt.add(fetched as usize) = self.formats[idx];
            }
            fetched += 1;
            idx += 1;
        }
        self.index.set(idx);
        if !pceltfetched.is_null() {
            unsafe {
                *pceltfetched = fetched;
            }
        }
        if fetched == celt {
            S_OK
        } else {
            S_FALSE
        }
    }

    fn Skip(&self, celt: u32) -> Result<()> {
        let next = self.index.get().saturating_add(celt as usize);
        if next <= self.formats.len() {
            self.index.set(next);
            Ok(())
        } else {
            self.index.set(self.formats.len());
            Err(S_FALSE.into())
        }
    }

    fn Reset(&self) -> Result<()> {
        self.index.set(0);
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumFORMATETC> {
        Ok(ChestEnumFormatEtc {
            formats: self.formats.clone(),
            index: Cell::new(self.index.get()),
        }
        .into())
    }
}
