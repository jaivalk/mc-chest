# Changelog

All notable changes to **mc-chest** will be documented in this file.

## [0.1.0] - 2026-12-14

### Added
- **System Tray Integration**: Authentic Minecraft Chest tray icon (`Shell_NotifyIconW`) with single-click toggle, right-click menu (*Open Chest*, *Open Vault Folder*, *Start with Windows*, *Quit*), and global drag-hover detection (`WH_MOUSE_LL` + `Shell_NotifyIconGetRect`) that pops the Chest open when dragging items over the tray icon.
- **Zero-Duplication Persistent Storage**:
  - Dropped files and folders are stored as path references in `%LOCALAPPDATA%\McChest\index.json` with zero disk duplication.
  - Short text snippets and URLs (`<= 256` characters) are stored inline in `index.json`; longer text (`> 256` chars) and images are stored in `%LOCALAPPDATA%\McChest\vault\`.
  - Deleting items removes all associated local cache and temporary inline files, and orphaned vault folders are pruned on startup.
- **Bidirectional Native Windows OLE Drag-and-Drop**:
  - `IDropTarget` accepts files, folders, text, URLs, PNGs, and DIBs/screenshots.
  - `IDropSource` + `IDataObject` (`DoDragDrop`) supports dragging files/folders (`CF_HDROP`) to Desktop/Explorer/apps and dragging text/URLs (`CF_UNICODETEXT`) directly into browser bars, chat inputs, and editors.
- **Minecraft Chest UI**:
  - Classic 9×3 paginated inventory grid with chunky 8×8 Mojangles-style pixel font, item count header, draggable window frame, live type-to-search, and a smooth marquee footer for long hovered names.
  - Free-slot placement and in-hand slot rearranging/swapping inside the open Chest.
  - `Ctrl + Click` multi-select rendered with the official Minecraft `hotbar_selection.png` ring, supporting multi-item drag-out, `Ctrl+C`, and `Del`.
  - Official Minecraft item sprites mapped per file type, plus embedded `.exe` icon extraction (`ExtractIconExW`) with Iron Pickaxe fallback.
  - Clipboard integration (`Ctrl+V` paste files/images/text/URLs, `Ctrl+C` copy raw text/URL or file paths).
