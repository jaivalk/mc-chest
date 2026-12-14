use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
struct BookData {
    pages: Vec<String>,
    current_page: usize,
}

impl Default for BookData {
    fn default() -> Self {
        Self {
            pages: vec![String::new()],
            current_page: 0,
        }
    }
}

pub struct Book {
    path: PathBuf,
    pub pages: Vec<String>,
    pub current_page: usize,
    /// Byte offset into `pages[current_page]` (always on a UTF-8 char boundary).
    pub cursor: usize,
}

impl Book {
    pub fn load_or_init(root_dir: Option<PathBuf>) -> Result<Self, String> {
        let root = root_dir.unwrap_or_else(crate::vault::Vault::default_root_dir);
        fs::create_dir_all(&root).map_err(|e| format!("create book dir: {e}"))?;
        let path = root.join("book.json");

        let mut data: BookData = if path.exists() {
            let raw = fs::read_to_string(&path).map_err(|e| format!("read book: {e}"))?;
            serde_json::from_str(&raw).unwrap_or_default()
        } else {
            BookData::default()
        };

        if data.pages.is_empty() {
            data.pages.push(String::new());
        }
        if data.current_page >= data.pages.len() {
            data.current_page = data.pages.len() - 1;
        }
        let cursor = data.pages[data.current_page].len();

        let book = Self {
            path,
            pages: data.pages,
            current_page: data.current_page,
            cursor,
        };
        book.save()?;
        Ok(book)
    }

    pub fn save(&self) -> Result<(), String> {
        let data = BookData {
            pages: self.pages.clone(),
            current_page: self.current_page,
        };
        let json = serde_json::to_string_pretty(&data).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, json).map_err(|e| format!("write tmp book: {e}"))?;
        fs::rename(&tmp, &self.path).map_err(|e| format!("rename book: {e}"))?;
        Ok(())
    }

    pub fn current_text(&self) -> &str {
        &self.pages[self.current_page]
    }

    pub fn insert_char(&mut self, ch: char) {
        let page = &mut self.pages[self.current_page];
        if page.chars().count() >= 1024 {
            return;
        }
        let idx = self.cursor.min(page.len());
        page.insert(idx, ch);
        self.cursor = idx + ch.len_utf8();
        let _ = self.save();
    }

    pub fn insert_str(&mut self, s: &str) {
        let normalized = s.replace("\r\n", "\n").replace('\r', "\n");
        for ch in normalized.chars() {
            if ch == '\n' || (ch >= ' ' && ch <= '~') {
                let page = &mut self.pages[self.current_page];
                if page.chars().count() >= 1024 {
                    break;
                }
                let idx = self.cursor.min(page.len());
                page.insert(idx, ch);
                self.cursor = idx + ch.len_utf8();
            }
        }
        let _ = self.save();
    }

    pub fn backspace(&mut self) {
        let page = &mut self.pages[self.current_page];
        let idx = self.cursor.min(page.len());
        if idx == 0 {
            return;
        }
        if let Some((prev_idx, _)) = page[..idx].char_indices().next_back() {
            page.remove(prev_idx);
            self.cursor = prev_idx;
            let _ = self.save();
        }
    }

    pub fn delete_forward(&mut self) {
        let page = &mut self.pages[self.current_page];
        let idx = self.cursor.min(page.len());
        if idx < page.len() {
            page.remove(idx);
            let _ = self.save();
        }
    }

    pub fn move_left(&mut self) {
        let page = &self.pages[self.current_page];
        let idx = self.cursor.min(page.len());
        if idx > 0 {
            if let Some((prev_idx, _)) = page[..idx].char_indices().next_back() {
                self.cursor = prev_idx;
            }
        }
    }

    pub fn move_right(&mut self) {
        let page = &self.pages[self.current_page];
        let idx = self.cursor.min(page.len());
        if idx < page.len() {
            if let Some(ch) = page[idx..].chars().next() {
                self.cursor = idx + ch.len_utf8();
            }
        }
    }

    pub fn next_page(&mut self) {
        if self.current_page + 1 < self.pages.len() {
            self.current_page += 1;
            self.cursor = self.pages[self.current_page].len();
            let _ = self.save();
        } else if !self.pages[self.current_page].trim().is_empty() {
            self.pages.push(String::new());
            self.current_page += 1;
            self.cursor = 0;
            let _ = self.save();
        }
    }

    pub fn prev_page(&mut self) {
        if self.current_page > 0 {
            // Trim trailing empty page when leaving it.
            if self.current_page + 1 == self.pages.len()
                && self.pages[self.current_page].is_empty()
                && self.pages.len() > 1
            {
                self.pages.pop();
            }
            self.current_page -= 1;
            self.cursor = self.pages[self.current_page].len();
            let _ = self.save();
        }
    }

    pub fn clear_current_page(&mut self) {
        self.pages[self.current_page].clear();
        self.cursor = 0;
        let _ = self.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn book_persists_pages_and_navigation() {
        let root = std::env::temp_dir().join(format!("mc_chest_book_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);

        {
            let mut b = Book::load_or_init(Some(root.clone())).unwrap();
            assert_eq!(b.pages.len(), 1);
            b.insert_str("Hello\nMinecraft");
            b.next_page();
            assert_eq!(b.pages.len(), 2);
            assert_eq!(b.current_page, 1);
            b.insert_str("Page two");
            b.backspace();
            assert_eq!(b.current_text(), "Page tw");
        }

        let mut b2 = Book::load_or_init(Some(root.clone())).unwrap();
        assert_eq!(b2.pages.len(), 2);
        assert_eq!(b2.current_page, 1);
        assert_eq!(b2.current_text(), "Page tw");
        b2.clear_current_page();
        b2.prev_page();
        assert_eq!(b2.pages.len(), 1);
        assert_eq!(b2.current_text(), "Hello\nMinecraft");

        let _ = fs::remove_dir_all(&root);
    }
}
