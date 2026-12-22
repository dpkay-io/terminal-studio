# Terminal Studio

![Platform](https://img.shields.io/badge/windows%20%7C%20macos%20%7C%20linux-blue)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
![productivity](https://img.shields.io/badge/productivity-blue)
![developer-tools](https://img.shields.io/badge/developer--tools-2ea44f)
[![Downloads](https://img.shields.io/github/downloads/dpkay-io/terminal-studio/total)](https://github.com/dpkay-io/terminal-studio/releases)
[![Latest Release](https://img.shields.io/github/v/release/dpkay-io/terminal-studio?include_prereleases)](https://github.com/dpkay-io/terminal-studio/releases/latest)
[![CI](https://github.com/dpkay-io/terminal-studio/actions/workflows/ci.yml/badge.svg)](https://github.com/dpkay-io/terminal-studio/actions/workflows/ci.yml)

> **Alpha software** — core features work, but expect bugs and breaking changes between releases. Bug reports are very welcome.

![Terminal Studio](assets/screenshot.png)

**Terminal Studio** is a GPU-accelerated terminal multiplexer built with Rust, [egui](https://github.com/emilk/egui), and the wgpu renderer. It combines multi-pane terminals with an integrated file browser, git diff viewer, markdown renderer, and a workspace system — all in a single frameless window with hardware-accelerated text rendering.

---

## Features

- **Multi-pane terminal** — split horizontally or vertically into as many panes as you need, each independently resizable with drag dividers
- **GPU rendering via wgpu** — smooth, pixel-perfect text rendered on the GPU through egui's wgpu backend
- **Full VTE/ANSI emulation** — 256-color, SGR attributes, mouse reporting, bracketed paste, alternate screen (same VTE parser as Alacritty)
- **Workspace system** — named workspaces bound to directories; custom accent color auto-activates when your CWD matches; open several folders at once, each with a distinct color picked for it
- **Drag and drop from the OS** — drop folders or files on the window to open them, or on a terminal to paste their paths
- **File browser** — recursive directory tree with `.gitignore` support; click any file to open it, `.md` files open in the markdown previewer
- **Git integration** — staged/unstaged diff viewer with colored hunks, inline/side-by-side modes, stage/unstage/commit/push from the UI
- **Command palette** — `Ctrl+Shift+P` for quick access to 50+ actions
- **Syntax highlighting** — powered by syntect (Sublime Text grammars) for file editor and diff views
- **15 built-in themes** — Catppuccin Mocha, Dracula, Nord, and more; switch in Settings
- **Configurable fonts & cursor** — adjust terminal font size, cursor style (block/underline/bar), and scrollback limit
- **Custom keybindings** — remap any shortcut via Settings or `keybindings.json`
- **In-terminal search** — `Ctrl+F` to search within the active terminal; cross-session fuzzy search in the session list
- **Integrated markdown renderer** — headers, bold, code blocks, lists, blockquotes
- **Integrated file editor** — edit any file in a center pane with `Ctrl+S` to save
- **Per-workspace notes** — scratch-pad scoped to each workspace, auto-saved
- **Session persistence** — open terminals and their CWDs are restored on next launch
- **System monitor** — live CPU, RAM, and network stats in the status bar (off by default; turn it on in Settings)
- **Auto-update** — checks GitHub releases once per day; one-click update from the toolbar
- **Multi-window** — open workspaces in separate OS windows

See [FEATURES.md](FEATURES.md) for the full feature list.

---

## Installation

### Download (recommended)

Grab the latest package for your platform from the [**Releases page**](https://github.com/dpkay-io/terminal-studio/releases/latest):

| Platform | Recommended | Bare binary |
|---|---|---|
| **Windows** x86-64 | [`terminal-studio-setup.exe`](https://github.com/dpkay-io/terminal-studio/releases/latest/download/terminal-studio-setup.exe) — installer with Start Menu shortcut, optional PATH, and uninstaller | `terminal-studio-windows.exe` |
| **macOS** Apple Silicon | [`terminal-studio-macos-arm.dmg`](https://github.com/dpkay-io/terminal-studio/releases/latest/download/terminal-studio-macos-arm.dmg) — drag-to-Applications disk image | `terminal-studio-macos-arm` |
| **Linux** x86-64 (Debian/Ubuntu) | [`terminal-studio-linux-amd64.deb`](https://github.com/dpkay-io/terminal-studio/releases/latest/download/terminal-studio-linux-amd64.deb) — `sudo apt install ./terminal-studio-linux-amd64.deb` (apt also installs the libraries it needs) | `terminal-studio-linux` |

> **Linux:** every release is started on Ubuntu 20.04, 22.04, 24.04 and 26.04, Debian 12 and 13, Fedora and Rocky Linux 9 before it is published. Other distributions with glibc 2.31 or newer should work. On Fedora and RHEL-family systems, use the bare binary with `libxkbcommon-x11`, `libXcursor`, `libXi` and `mesa-libEGL` installed.

> The bare binaries are single-file executables — download, make executable (`chmod +x` on Unix), and run. No installer needed.

### Shell one-liner

**Linux / macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/dpkay-io/terminal-studio/master/scripts/install.sh | sh
```

Downloads the latest release binary to `~/.local/bin/terminal-studio`. Override the destination with `INSTALL_DIR=/your/path`.

**Windows (PowerShell)**

```powershell
iwr https://raw.githubusercontent.com/dpkay-io/terminal-studio/master/scripts/install.ps1 | iex
```

Installs to `%LOCALAPPDATA%\terminal-studio\terminal-studio.exe`.

### Homebrew (macOS)

```sh
brew tap dpkay-io/terminal-studio https://github.com/dpkay-io/terminal-studio
brew install --cask dpkay-io/terminal-studio/terminal-studio
```

Using the full `dpkay-io/terminal-studio/terminal-studio` name makes Homebrew trust this cask (Homebrew refuses to load casks from third-party taps until they are trusted). The cask lives in this repo (`Casks/terminal-studio.rb`). Updating from inside the app runs Homebrew for you, so `brew list --versions terminal-studio` always shows what is installed; `brew upgrade --cask terminal-studio` works too.

> Releasing: bump `version` in both `Cargo.toml` and `Casks/terminal-studio.rb` in the release PR. `cargo test` and `scripts/release.sh` refuse to proceed if they differ.

---

### Building from Source

#### Prerequisites

**All platforms** — Rust stable toolchain 1.75 or newer:

```sh
curl https://sh.rustup.rs -sSf | sh        # Linux / macOS
winget install Rustlang.Rustup              # Windows
```

**Windows** — [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload (required for MSVC linking).

**Linux**

```sh
sudo apt install pkg-config libxkbcommon-dev libwayland-dev
# X11 (optional):
sudo apt install libx11-dev libxcb1-dev
```

> **Locale note:** If your `LANG` is set to a bare locale without a UTF-8 codeset (e.g. `en_IN` instead of `en_IN.UTF-8`), you may see a flood of `xkbcommon: ERROR` messages about Compose file parsing at startup. The app still works — only Compose/dead-key input is affected. Fix by setting `LANG=en_IN.UTF-8` (or your locale's `.UTF-8` variant) in `/etc/default/locale` or `~/.profile`.

**macOS**

```sh
xcode-select --install
```

#### Build

```sh
git clone https://github.com/dpkay-io/terminal-studio
cd terminal-studio
cargo build --release
# Binary: target/release/terminal-studio  (terminal-studio.exe on Windows)
```

---

## Updating

Terminal Studio checks for updates automatically once per day. When an update is available, an **Update** button appears in the toolbar.

**To update manually:** open Settings (`Ctrl+Shift+,`) → scroll to **About** → click **Update to vX.Y.Z**.

The update downloads in the background. When ready, click **Restart to finish update**. Your terminal sessions are preserved when "Restore last session" is enabled in Settings.

---

## Usage

### Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+Shift+P` | Open command palette |
| `Ctrl+Shift+C` | Copy selection |
| `Ctrl+Shift+V` | Paste from clipboard |
| `Ctrl+S` | Save the active file-editor pane |
| `Ctrl+F` | Find in terminal |
| `Ctrl+Shift+\` | Split pane horizontally |
| `Ctrl+Shift+-` | Split pane vertically |
| `Ctrl+Shift+W` | Close active pane |
| `Alt+Arrow` | Move focus between split panes |
| `Ctrl+Tab` | Next tab |
| `Ctrl+Shift+Tab` | Previous tab |
| `Ctrl+Shift+,` | Open settings |

**On macOS** the keys are the same; use `⌘` where these say `Ctrl` (`⇧⌘P` opens the command palette, `⇧⌘\` splits). The few chords macOS reserves keep their key and drop Shift or swap the modifier: tabs are `⌘1`–`⌘9`, help is `⌘/`, focus terminal is `` ⌃` ``, the quick switcher is `⌃⇧Space`, and full screen is `⌃⌘F` instead of `F11`. `⌘C` and `⌘V` also copy and paste. Press `⌘/` to see the full list.

Terminal key sequences (`Ctrl+L`, `Ctrl+D`, `Ctrl+C`, etc.) pass through directly to the running shell. All shortcuts are customizable in Settings or via `keybindings.json`.

### Managing panes

- Click **+** in the tab bar to open a new terminal pane.
- Use `Ctrl+Shift+\` / `Ctrl+Shift+-` to split the active pane.
- Drag the divider between split panes to resize.
- Drag a row in the session list to reorder the list (the tabs above each split keep their order).
- Close a pane with its **×** button or `Ctrl+Shift+W`.

### Workspaces

1. Click **+ Workspace** in the left sidebar.
2. Enter a name and select the root directory.
3. An accent color is assigned automatically, chosen to stand apart from the colors already in use (pick another to override).
4. Whenever a terminal's CWD falls under a workspace path, that workspace activates and its color tints the UI.

**+ New → Open Folder…** lets you pick several folders at once (⌘/Ctrl-click in the picker). Each opens in its own terminal and is saved as a workspace with its own name and color, ready to go — press Enter, or adjust any of them first. Dragging folders onto the window from Finder or Explorer does the same.

### Drag and drop from the OS

- Drop on a **terminal**: the paths are pasted there, shell-quoted.
- Drop **anywhere else** (session list, tab bar, an editor, the side panels): folders open as with Open Folder, files open in the editor (in the split you dropped them on).
- While you drag, the spot the drop would land in is highlighted and tells you which of the two it will do. Binary files and files over 16 MB are not opened.

### File browser and editor

- The right panel shows the directory tree for the active terminal's CWD.
- Click any file to open it in an editor pane; `.md` files open in the markdown previewer.
- `Ctrl+S` saves changes.

### Git diff viewer

Switch to the **Git** tab in the right panel for a live diff of the working tree relative to HEAD. Files are grouped into staged and unstaged sections. Click any file to expand its hunk view (inline or side-by-side). Stage, unstage, commit, and push directly from the UI.

---

## Development

```sh
cargo run                           # debug build (faster compile)
cargo test                          # all unit tests
cargo clippy                        # lints
RUST_LOG=debug cargo run            # with debug logging (Linux / macOS)
$env:RUST_LOG="debug"; cargo run    # Windows PowerShell
```

---

## Data and Configuration

All state is stored in a platform-specific directory — no config files next to the binary.

| Platform | Path |
|---|---|
| Windows | `%APPDATA%\terminal-studio\` |
| Linux / macOS | `~/.config/terminal-studio/` |

| File | Contents |
|---|---|
| `session.json` | Open panes, CWDs, active workspace, panel layout |
| `workspaces.json` | Workspace definitions (name, path, color) |
| `notes.json` | Per-workspace scratch-pad notes |
| `settings.json` | User preferences (theme, font size, cursor style, scrollback) |
| `keybindings.json` | Custom keyboard shortcuts |

Delete the directory to reset all state.

---

## Platform Support

| Feature | Windows | Linux | macOS |
|---|---|---|---|
| PTY backend | ConPTY | openpty | openpty |
| Default shell | PowerShell | Bash | Bash |
| File watcher | ReadDirectoryChangesW | inotify | FSEvents |
| State directory | `%APPDATA%` | `~/.config` | `~/.config` |

---

## Alpha Status

Known gaps:

- Linux and macOS are less tested than Windows
- The terminal emulator handles most TUI apps well but may have gaps with advanced escape sequences
- Split pane layout is not persisted across restarts

If you hit a bug, please [open an issue](https://github.com/dpkay-io/terminal-studio/issues). Include your OS, shell, and the app or escape sequence that triggered the problem.

---

## Contributing

Bug reports are the most helpful contribution right now. For non-trivial code changes, open an issue to discuss first.

See [CONTRIBUTING.md](CONTRIBUTING.md) for details.

---

## License

Apache License, Version 2.0 — see [LICENSE](LICENSE).
