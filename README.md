<p align="center">
  <img src="assets/chest.png" alt="Minecraft Chest" width="72" height="72" />
</p>

<h1 align="center">mc-chest</h1>

<p align="center">
  <strong>A lightweight (~1.1 MB), native Rust Minecraft Chest pinned to your Windows System Tray.</strong><br />
  Drag files, folders, links, text snippets, or screenshots in—and pull them back out anywhere, anytime.
</p>

---

## Download & Quick Start

1. Download **`mc-chest-windows-x64.exe`** from the [**Latest Release**](https://github.com/jaivalk/mc-chest/releases/latest).
2. Run `mc-chest-windows-x64.exe` (no installer or runtime dependencies required).
3. **Windows 11 Tip:** Click the `^` overflow chevron in the system tray once and drag the Minecraft Chest icon onto the visible taskbar tray so it stays pinned.

---

## Features

- **Hover-to-Drop on System Tray:** Dragging anything from File Explorer, Desktop, or a browser over the tray icon automatically pops the Chest open right under your cursor for a seamless single-motion drop.
- **Single-Click Tray Toggle:** Left-click the tray icon to open or close the Chest; right-click for *Open Chest*, *Open Vault Folder*, *Start with Windows*, or *Quit*.
- **Zero Disk Duplication:**
  - Dropped **files and folders** are stored as lightweight path references in `%LOCALAPPDATA%\McChest\index.json`—no duplicate copies on disk.
  - Short **text snippets and URLs** (`<= 256` characters) are stored inline in `index.json` without creating `.txt`/`.url` files.
  - Longer text (`> 256` chars) and pasted/dragged **images** are saved in `%LOCALAPPDATA%\McChest\vault\`, and deleting an item removes all associated local cache/temp files.
- **Bidirectional Native Windows OLE Drag-and-Drop:**
  - Drag **files/folders** out to Desktop, File Explorer, Discord, Slack, or any app (`CF_HDROP`).
  - Drag **text/URLs** out directly into browser address bars, search boxes, chat inputs, or editors (`CF_UNICODETEXT`).
- **Free Slot Placement & `Ctrl` Multi-Select:**
  - Drop items onto any free slot, or drag items in-hand inside the Chest to rearrange/swap slots without holding `Shift`.
  - `Ctrl + Click` to multi-select items with the official Minecraft hotbar selection ring (`hotbar_selection.png`), then drag all selected items out together, `Ctrl+C`, or `Del`.
- **Book & Quill Notes:**
  - Click the **Book & Quill** icon in the Chest header (or **Open Notebook** in the tray menu) to open an official Minecraft `book.png` parchment notebook with multi-page notes auto-saved locally in `%LOCALAPPDATA%\McChest\book.json`.
  - Features official `page_forward` / `page_backward` arrows, matching pixel-art **Eraser** & **`X`** icons, `Ctrl+V` / `Ctrl+C`, and keeps the Chest open alongside your notes.
- **Authentic Minecraft UI & File-Type Icons:**
  - Classic 9×3 paginated Minecraft Chest grid with chunky 8×8 Mojangles-style pixel typography, draggable window frame, live type-to-search, and a smooth marquee footer for long filenames.
  - Executables (`.exe`) keep their own embedded icon if present, falling back to the Iron Pickaxe.

---

## Controls & Shortcuts

| Action | Result |
| :--- | :--- |
| **Left-click tray icon** | Toggle Chest open / closed |
| **Drag over tray icon** | Auto-open Chest drop portal under cursor |
| **Right-click tray icon** | Tray menu (*Open Chest*, *Open Vault Folder*, *Start with Windows*, *Quit*) |
| **Drag frame / header / footer** | Move the open Chest anywhere on screen |
| **Drag item inside Chest** | Move to any free slot or swap slots |
| **Drag item past Chest edge** | Native Windows drag-out to Desktop / Explorer / Browser / Apps |
| **`Ctrl + Click`** | Toggle multi-select on item |
| **Double-click item** | Open file, folder, or URL with default Windows app |
| **Right-click item** | Slot menu (*Open*, *Copy*, *Reveal in Explorer*, *Remove from Chest*) |
| **Type while open** | Live search filter |
| **`Ctrl + V`** | Paste files, images/screenshots, text, or URLs from clipboard |
| **`Ctrl + C`** | Copy selected or hovered item(s) (raw text/URL or file paths) |
| **`Del`** | Remove selected or hovered item(s) from Chest |
| **`Esc`** | Clear selection → clear search → close Chest |

---

## Minecraft File-Type Icons

| File Type | Minecraft Item |
| :--- | :--- |
| Folders | Chest |
| Executables (`.exe` without embedded icon, `.msi`, `.bat`, `.cmd`, `.dll`) | Iron Pickaxe *(or `.exe`'s own icon)* |
| PDFs (`.pdf`) | Enchanted Book |
| Documents & Slides (`.doc`, `.docx`, `.ppt`, `.pptx`, `.rtf`, `.odt`) | Written Book |
| Notes & Text (`.txt`, `.md`, `.log`, `.ini`, `.cfg`, `.env`) | Book and Quill |
| Data & Configs (`.csv`, `.xlsx`, `.json`, `.yaml`, `.toml`, `.xml`, `.sql`) | Filled Map |
| Code & Scripts (`.rs`, `.py`, `.js`, `.ts`, `.c`, `.cpp`, `.java`, `.go`, `.html`, `.css`, `.sh`, `.ps1`) | Redstone |
| Images (`.png`, `.jpg`, `.jpeg`, `.webp`, `.gif`, `.bmp`, `.svg`, `.ico`) | Painting |
| Videos (`.mp4`, `.mkv`, `.mov`, `.avi`, `.webm`) | Eye of Ender |
| Audio (`.mp3`, `.wav`, `.flac`, `.ogg`, `.m4a`, `.aac`) | Music Disc (`cat`) |
| Archives (`.zip`, `.rar`, `.7z`, `.tar`, `.gz`, `.iso`) | Bundle |
| URLs & Shortcuts (`.url`, `.lnk`) | Compass |
| 3D Models & CAD (`.obj`, `.stl`, `.glb`, `.step`, `.blend`) | Amethyst Shard |
| Fonts (`.ttf`, `.otf`, `.woff`, `.woff2`) | Feather |
| Other Files | Paper |

---

## Build from Source

Requires Rust (`1.80+`) on Windows:

```powershell
cargo test
cargo build --release
```

The compiled binary will be at `target\release\mc-chest.exe`.

---

## License

[MIT](LICENSE)
