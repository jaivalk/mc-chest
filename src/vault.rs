use image::imageops::FilterType;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};
use windows::core::PCWSTR;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::UI::Shell::ExtractIconExW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

pub const ICON_SIZE: usize = 32;
pub const INLINE_TEXT_THRESHOLD: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ItemKind {
    File,
    Folder,
    Text,
    Url,
    Image,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChestItem {
    pub id: u64,
    pub name: String,
    /// Relative path from `vault_dir` when `is_managed == true`, or full path when `is_managed == false`.
    pub rel_path: String,
    #[serde(default = "default_true")]
    pub is_managed: bool,
    #[serde(default)]
    pub inline_content: Option<String>,
    #[serde(default)]
    pub slot: usize,
    pub kind: ItemKind,
    pub size_bytes: u64,
    pub item_count: u32,
    pub added_epoch_secs: u64,
    pub original_path: Option<String>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct VaultIndex {
    next_id: u64,
    items: Vec<ChestItem>,
}

pub struct Vault {
    pub _root_dir: PathBuf,
    pub vault_dir: PathBuf,
    index_path: PathBuf,
    next_id: u64,
    pub items: Vec<ChestItem>,
    icon_cache: HashMap<u64, Vec<u8>>,
}

impl Vault {
    pub fn default_root_dir() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("McChest")
    }

    pub fn load_or_init(root_dir: Option<PathBuf>) -> Result<Self, String> {
        let root_dir = root_dir.unwrap_or_else(Self::default_root_dir);
        let vault_dir = root_dir.join("vault");
        let index_path = root_dir.join("index.json");

        fs::create_dir_all(&vault_dir).map_err(|e| format!("create vault dir: {e}"))?;

        let index: VaultIndex = if index_path.exists() {
            let raw = fs::read_to_string(&index_path).map_err(|e| format!("read index: {e}"))?;
            serde_json::from_str(&raw).unwrap_or_default()
        } else {
            VaultIndex {
                next_id: 1,
                items: Vec::new(),
            }
        };

        // Filter out items whose files no longer exist on disk, and ensure unique slots.
        let mut used_slots = HashSet::new();
        let mut valid_items: Vec<ChestItem> = Vec::new();
        for mut it in index.items {
            let exists = if it.inline_content.is_some() {
                true
            } else if it.is_managed {
                vault_dir.join(&it.rel_path).exists()
            } else {
                Path::new(&it.rel_path).exists()
            };
            if !exists {
                continue;
            }
            if used_slots.contains(&it.slot) {
                let mut free = 0usize;
                while used_slots.contains(&free) {
                    free += 1;
                }
                it.slot = free;
            }
            used_slots.insert(it.slot);
            valid_items.push(it);
        }

        // Prune any orphaned managed directories in `vault_dir` that are no longer in `valid_items`.
        let active_managed_ids: HashSet<String> = valid_items
            .iter()
            .filter(|it| it.is_managed)
            .map(|it| it.id.to_string())
            .collect();
        if let Ok(entries) = fs::read_dir(&vault_dir) {
            for entry in entries.flatten() {
                if let Some(name) = entry.file_name().to_str() {
                    if !active_managed_ids.contains(name) && entry.path().is_dir() {
                        let _ = fs::remove_dir_all(entry.path());
                    }
                }
            }
        }

        let next_id = index
            .next_id
            .max(valid_items.iter().map(|i| i.id + 1).max().unwrap_or(1));

        let vault = Self {
            _root_dir: root_dir,
            vault_dir,
            index_path,
            next_id,
            items: valid_items,
            icon_cache: HashMap::new(),
        };
        vault.save_index()?;
        Ok(vault)
    }

    pub fn item_abs_path(&self, item: &ChestItem) -> PathBuf {
        if let Some(ref text) = item.inline_content {
            // Materialize into temp only on demand (e.g. drag-out or open).
            let temp_dir = std::env::temp_dir().join("McChestInline");
            let _ = fs::create_dir_all(&temp_dir);
            let ext = if item.kind == ItemKind::Url { "url" } else { "txt" };
            let fname = format!("item_{}.{ext}", item.id);
            let dst = temp_dir.join(fname);
            let body = if item.kind == ItemKind::Url {
                format!("[InternetShortcut]\r\nURL={text}\r\n")
            } else {
                text.clone()
            };
            let _ = fs::write(&dst, body.as_bytes());
            return dst;
        }
        if item.is_managed {
            self.vault_dir.join(&item.rel_path)
        } else {
            PathBuf::from(&item.rel_path)
        }
    }

    pub fn item_at_slot(&self, slot: usize) -> Option<&ChestItem> {
        self.items.iter().find(|it| it.slot == slot)
    }

    pub fn max_slot(&self) -> usize {
        self.items.iter().map(|it| it.slot).max().unwrap_or(0)
    }

    pub fn first_free_slot(&self, preferred: Option<usize>) -> usize {
        let mut s = preferred.unwrap_or(0);
        while self.items.iter().any(|it| it.slot == s) {
            s += 1;
        }
        s
    }

    pub fn move_or_swap_slot(&mut self, from_slot: usize, to_slot: usize) -> bool {
        if from_slot == to_slot {
            return false;
        }
        let Some(from_idx) = self.items.iter().position(|it| it.slot == from_slot) else {
            return false;
        };
        if let Some(to_idx) = self.items.iter().position(|it| it.slot == to_slot) {
            self.items[from_idx].slot = to_slot;
            self.items[to_idx].slot = from_slot;
        } else {
            self.items[from_idx].slot = to_slot;
        }
        let _ = self.save_index();
        true
    }

    pub fn save_index(&self) -> Result<(), String> {
        let index = VaultIndex {
            next_id: self.next_id,
            items: self.items.clone(),
        };
        let json = serde_json::to_string_pretty(&index).map_err(|e| e.to_string())?;
        let tmp = self.index_path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("write tmp index: {e}"))?;
        fs::rename(&tmp, &self.index_path).map_err(|e| format!("rename index: {e}"))?;
        Ok(())
    }

    pub fn add_paths(&mut self, paths: &[PathBuf], target_slot: Option<usize>) -> Vec<u64> {
        let mut added = Vec::new();
        let mut next_preferred = target_slot;
        for src in paths {
            if !src.exists() {
                continue;
            }
            let abs_str = src.to_string_lossy().to_string();
            // Skip if this exact path is already in the chest.
            if self.items.iter().any(|it| !it.is_managed && it.rel_path == abs_str) {
                continue;
            }

            let id = self.next_id;
            self.next_id += 1;
            let slot = self.first_free_slot(next_preferred);
            next_preferred = Some(slot + 1);

            let file_name = src
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| abs_str.clone());

            let is_dir = src.is_dir();
            let (size_bytes, item_count) = compute_stats_fast(src);
            let kind = if is_dir {
                ItemKind::Folder
            } else if is_image_ext(src) {
                ItemKind::Image
            } else {
                ItemKind::File
            };

            let item = ChestItem {
                id,
                name: file_name,
                rel_path: abs_str.clone(),
                is_managed: false,
                inline_content: None,
                slot,
                kind,
                size_bytes,
                item_count,
                added_epoch_secs: now_epoch_secs(),
                original_path: Some(abs_str),
            };
            self.items.push(item);
            added.push(id);
        }

        if !added.is_empty() {
            let _ = self.save_index();
        }
        added
    }

    pub fn add_text_or_url(&mut self, text: &str, target_slot: Option<usize>) -> Option<u64> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return None;
        }

        let id = self.next_id;
        self.next_id += 1;
        let slot = self.first_free_slot(target_slot);

        let is_url = (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
            && !trimmed.contains('\n');
        let kind = if is_url { ItemKind::Url } else { ItemKind::Text };

        // Keep short text and URLs inline in index.json without creating files on disk.
        if trimmed.chars().count() <= INLINE_TEXT_THRESHOLD {
            let display_name: String = trimmed.lines().next().unwrap_or(trimmed).trim().to_string();
            let item = ChestItem {
                id,
                name: display_name,
                rel_path: String::new(),
                is_managed: false,
                inline_content: Some(trimmed.to_string()),
                slot,
                kind,
                size_bytes: trimmed.len() as u64,
                item_count: 1,
                added_epoch_secs: now_epoch_secs(),
                original_path: None,
            };
            self.items.push(item);
            let _ = self.save_index();
            return Some(id);
        }

        let slot_dir = self.vault_dir.join(format!("{id}"));
        fs::create_dir_all(&slot_dir).ok()?;

        let (file_name, display_name, content) = if is_url {
            let host = trimmed
                .trim_start_matches("https://")
                .trim_start_matches("http://")
                .split('/')
                .next()
                .unwrap_or("link")
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == '.' || *c == '-')
                .take(28)
                .collect::<String>();
            let fname = format!("{host}_{id}.url");
            let body = format!("[InternetShortcut]\r\nURL={trimmed}\r\n");
            (fname, trimmed.to_string(), body)
        } else {
            let preview: String = trimmed
                .lines()
                .next()
                .unwrap_or("note")
                .chars()
                .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '_' || *c == '-')
                .take(24)
                .collect::<String>()
                .trim()
                .to_string();
            let base = if preview.is_empty() {
                format!("note_{id}")
            } else {
                preview
            };
            let fname = format!("{base}.txt");
            (fname.clone(), fname, trimmed.to_string())
        };

        let dst = slot_dir.join(&file_name);
        fs::write(&dst, content.as_bytes()).ok()?;

        let item = ChestItem {
            id,
            name: display_name,
            rel_path: format!("{id}/{file_name}"),
            is_managed: true,
            inline_content: None,
            slot,
            kind,
            size_bytes: content.len() as u64,
            item_count: 1,
            added_epoch_secs: now_epoch_secs(),
            original_path: None,
        };
        self.items.push(item);
        let _ = self.save_index();
        Some(id)
    }

    pub fn add_png_bytes(
        &mut self,
        png_bytes: &[u8],
        prefix: &str,
        target_slot: Option<usize>,
    ) -> Option<u64> {
        let id = self.next_id;
        self.next_id += 1;
        let slot = self.first_free_slot(target_slot);

        let slot_dir = self.vault_dir.join(format!("{id}"));
        fs::create_dir_all(&slot_dir).ok()?;

        let fname = format!("{prefix}_{id}.png");
        let dst = slot_dir.join(&fname);
        fs::write(&dst, png_bytes).ok()?;

        let item = ChestItem {
            id,
            name: fname.clone(),
            rel_path: format!("{id}/{fname}"),
            is_managed: true,
            inline_content: None,
            slot,
            kind: ItemKind::Image,
            size_bytes: png_bytes.len() as u64,
            item_count: 1,
            added_epoch_secs: now_epoch_secs(),
            original_path: None,
        };
        self.items.push(item);
        let _ = self.save_index();
        Some(id)
    }

    pub fn remove_item(&mut self, id: u64) -> bool {
        if let Some(pos) = self.items.iter().position(|it| it.id == id) {
            let item = self.items.remove(pos);
            self.icon_cache.remove(&id);
            if item.is_managed {
                let abs = self.item_abs_path(&item);
                if let Some(parent) = abs.parent() {
                    if parent.starts_with(&self.vault_dir) && parent != self.vault_dir {
                        let _ = fs::remove_dir_all(parent);
                    }
                }
            }
            let id_dir = self.vault_dir.join(format!("{id}"));
            if id_dir.exists() {
                let _ = fs::remove_dir_all(id_dir);
            }
            // Clean up any materialized inline temp files.
            let inline_dir = std::env::temp_dir().join("McChestInline");
            let _ = fs::remove_file(inline_dir.join(format!("item_{id}.txt")));
            let _ = fs::remove_file(inline_dir.join(format!("item_{id}.url")));

            let _ = self.save_index();
            true
        } else {
            false
        }
    }

    /// Returns a 32x32 RGBA pixel buffer for the item's Minecraft-style file-type icon.
    pub fn get_icon_rgba(&mut self, id: u64) -> &[u8] {
        if !self.icon_cache.contains_key(&id) {
            let rgba = if let Some(item) = self.items.iter().find(|it| it.id == id) {
                let abs = self.item_abs_path(item);
                mc_icon_for_item(&abs, item.kind)
            } else {
                vec![0u8; ICON_SIZE * ICON_SIZE * 4]
            };
            self.icon_cache.insert(id, rgba);
        }
        self.icon_cache.get(&id).unwrap()
    }
}

fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn is_image_ext(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "ico" | "svg")
    )
}

fn compute_stats_fast(path: &Path) -> (u64, u32) {
    if path.is_file() {
        let len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        return (len, 1);
    }
    let mut total = 0u64;
    let mut count = 0u32;
    if let Ok(entries) = fs::read_dir(path) {
        for entry in entries.flatten() {
            count = count.saturating_add(1);
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    total = total.saturating_add(meta.len());
                }
            }
        }
    }
    (total, count.max(1))
}

#[derive(Clone, Copy)]
enum McIcon {
    Chest,
    Paper,
    WritableBook,
    WrittenBook,
    EnchantedBook,
    FilledMap,
    Redstone,
    Painting,
    EnderEye,
    MusicDisc,
    Bundle,
    IronPickaxe,
    Compass,
    AmethystShard,
    Feather,
}

fn mc_icon_for_item(path: &Path, kind: ItemKind) -> Vec<u8> {
    if kind == ItemKind::File {
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        if matches!(ext.as_deref(), Some("exe")) {
            if let Some(exe_icon) = extract_exe_icon_rgba(path) {
                return exe_icon;
            }
            return decode_mc_sprite(McIcon::IronPickaxe).clone();
        }
    }

    let icon = match kind {
        ItemKind::Folder => McIcon::Chest,
        ItemKind::Url => McIcon::Compass,
        ItemKind::Text => McIcon::WritableBook,
        ItemKind::Image => McIcon::Painting,
        ItemKind::File => {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            match ext.as_deref() {
                Some("pdf") => McIcon::EnchantedBook,
                Some("doc" | "docx" | "rtf" | "odt" | "ppt" | "pptx") => McIcon::WrittenBook,
                Some("txt" | "md" | "log" | "ini" | "cfg" | "env") => McIcon::WritableBook,
                Some("csv" | "xlsx" | "xls" | "json" | "yaml" | "yml" | "toml" | "xml" | "sql" | "db") => {
                    McIcon::FilledMap
                }
                Some(
                    "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "cpp" | "h" | "hpp" | "java"
                    | "go" | "cs" | "html" | "css" | "scss" | "sh" | "ps1" | "lua",
                ) => McIcon::Redstone,
                Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "svg") => {
                    McIcon::Painting
                }
                Some("mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "flv") => McIcon::EnderEye,
                Some("mp3" | "wav" | "flac" | "ogg" | "m4a" | "aac" | "opus") => McIcon::MusicDisc,
                Some("zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso") => McIcon::Bundle,
                Some("exe" | "msi" | "bat" | "cmd" | "appx" | "msix" | "dll") => McIcon::IronPickaxe,
                Some("url" | "lnk" | "webloc") => McIcon::Compass,
                Some("obj" | "stl" | "glb" | "gltf" | "step" | "stp" | "blend" | "fbx") => {
                    McIcon::AmethystShard
                }
                Some("ttf" | "otf" | "woff" | "woff2") => McIcon::Feather,
                _ => McIcon::Paper,
            }
        }
    };
    decode_mc_sprite(icon).clone()
}

fn decode_mc_sprite(icon: McIcon) -> &'static Vec<u8> {
    static CACHE: OnceLock<[Vec<u8>; 15]> = OnceLock::new();
    let table = CACHE.get_or_init(|| {
        [
            load_png_32(include_bytes!("../assets/chest.png")),
            load_png_32(include_bytes!("../assets/items/paper.png")),
            load_png_32(include_bytes!("../assets/items/writable_book.png")),
            load_png_32(include_bytes!("../assets/items/written_book.png")),
            load_png_32(include_bytes!("../assets/items/enchanted_book.png")),
            load_png_32(include_bytes!("../assets/items/filled_map.png")),
            load_png_32(include_bytes!("../assets/items/redstone.png")),
            load_png_32(include_bytes!("../assets/items/painting.png")),
            load_png_32(include_bytes!("../assets/items/ender_eye.png")),
            load_png_32(include_bytes!("../assets/items/music_disc_cat.png")),
            load_png_32(include_bytes!("../assets/items/bundle.png")),
            load_png_32(include_bytes!("../assets/items/iron_pickaxe.png")),
            load_png_32(include_bytes!("../assets/items/compass_16.png")),
            load_png_32(include_bytes!("../assets/items/amethyst_shard.png")),
            load_png_32(include_bytes!("../assets/items/feather.png")),
        ]
    });
    &table[icon as usize]
}

fn extract_exe_icon_rgba(path: &Path) -> Option<Vec<u8>> {
    use std::os::windows::ffi::OsStrExt;
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);

    let mut hicon = HICON::default();
    let count = unsafe { ExtractIconExW(PCWSTR(wide.as_ptr()), 0, Some(&mut hicon), None, 1) };
    if count == 0 || hicon.is_invalid() {
        return None;
    }

    let mut icon_info = ICONINFO::default();
    let ok = unsafe { GetIconInfo(hicon, &mut icon_info).is_ok() };
    if !ok {
        unsafe {
            let _ = DestroyIcon(hicon);
        }
        return None;
    }

    let hbm = if !icon_info.hbmColor.is_invalid() {
        icon_info.hbmColor
    } else {
        icon_info.hbmMask
    };

    let mut bmp = BITMAP::default();
    let got = unsafe {
        GetObjectW(
            hbm,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut _),
        )
    };
    if got == 0 || bmp.bmWidth <= 0 || bmp.bmHeight <= 0 {
        unsafe {
            if !icon_info.hbmColor.is_invalid() {
                let _ = DeleteObject(icon_info.hbmColor);
            }
            if !icon_info.hbmMask.is_invalid() {
                let _ = DeleteObject(icon_info.hbmMask);
            }
            let _ = DestroyIcon(hicon);
        }
        return None;
    }

    let w = bmp.bmWidth as usize;
    let h = bmp.bmHeight.unsigned_abs() as usize;
    let mut bgra = vec![0u8; w * h * 4];
    let mut bi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w as i32,
            biHeight: -(h as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    unsafe {
        let hdc = CreateCompatibleDC(None);
        GetDIBits(
            hdc,
            hbm,
            0,
            h as u32,
            Some(bgra.as_mut_ptr() as *mut _),
            &mut bi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(hdc);
        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask);
        }
        let _ = DestroyIcon(hicon);
    }

    for px in bgra.chunks_exact_mut(4) {
        px.swap(0, 2);
    }

    if w == ICON_SIZE && h == ICON_SIZE {
        return Some(bgra);
    }
    let img = image::RgbaImage::from_raw(w as u32, h as u32, bgra)?;
    let resized = image::DynamicImage::ImageRgba8(img)
        .resize_exact(ICON_SIZE as u32, ICON_SIZE as u32, FilterType::Triangle)
        .to_rgba8();
    Some(resized.into_raw())
}

fn load_png_32(bytes: &[u8]) -> Vec<u8> {
    if let Ok(img) = image::load_from_memory(bytes) {
        img.resize_exact(ICON_SIZE as u32, ICON_SIZE as u32, FilterType::Nearest)
            .to_rgba8()
            .into_raw()
    } else {
        vec![0u8; ICON_SIZE * ICON_SIZE * 4]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mc_chest_test_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn vault_persists_references_and_slots() {
        let root = temp_root("persist");
        let src_dir = root.join("src");
        fs::create_dir_all(&src_dir).unwrap();
        let f1 = src_dir.join("hello.txt");
        let f2 = src_dir.join("code.rs");
        fs::write(&f1, b"first").unwrap();
        fs::write(&f2, b"fn main() {}").unwrap();

        {
            let mut v = Vault::load_or_init(Some(root.join("app"))).unwrap();
            let ids = v.add_paths(&[f1.clone(), f2.clone()], Some(5));
            assert_eq!(ids.len(), 2);
            assert_eq!(v.items[0].slot, 5);
            assert_eq!(v.items[1].slot, 6);
            assert!(!v.items[0].is_managed);
            assert!(v.move_or_swap_slot(5, 12));
            assert_eq!(v.items[0].slot, 12);
        }

        // Reload from disk and verify persistence.
        let mut v2 = Vault::load_or_init(Some(root.join("app"))).unwrap();
        assert_eq!(v2.items.len(), 2);
        assert!(v2.item_at_slot(12).is_some());
        let id0 = v2.items[0].id;
        assert!(v2.remove_item(id0));
        // Removing referenced file from chest MUST keep original file on disk.
        assert!(f1.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn vault_stashes_text_and_url() {
        let root = temp_root("text_url");
        let mut v = Vault::load_or_init(Some(root.join("app"))).unwrap();
        let u_id = v.add_text_or_url("https://example.com/docs", None).unwrap();
        let t_id = v.add_text_or_url("remember to buy milk", Some(4)).unwrap();
        let long_text = "x".repeat(INLINE_TEXT_THRESHOLD + 20);
        let l_id = v.add_text_or_url(&long_text, Some(5)).unwrap();

        assert_eq!(v.items.len(), 3);
        let u = v.items.iter().find(|i| i.id == u_id).unwrap();
        let t = v.items.iter().find(|i| i.id == t_id).unwrap();
        let l = v.items.iter().find(|i| i.id == l_id).unwrap();
        assert_eq!(u.kind, ItemKind::Url);
        assert!(u.inline_content.is_some());
        assert!(!u.is_managed);
        assert_eq!(t.kind, ItemKind::Text);
        assert!(t.inline_content.is_some());
        assert_eq!(t.slot, 4);
        assert!(l.inline_content.is_none());
        assert!(l.is_managed);
        let _ = fs::remove_dir_all(&root);
    }
}
