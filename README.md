# Terminarus

A small GPU-rendered terminal emulator written in Rust, with a glass title bar,
tabs, split panes and a TOML config that reloads as you save.

![Welcome animation](docs/welcome.gif)

![Tabs and split panes](docs/panes.png)

## Status

Early (v0.1.1). Developed and tried on **Windows 11**. Linux and macOS build and pass the tests in CI,
but the window has not been tried on real machines yet; reports are welcome.

## Features

- OpenGL rendering; redraws only when something changes
- Tabs and split panes: drag to resize, zoom one temporarily
- Several windows; drag a tab off the bar to give it its own window
- Reopens your last windows, tabs, panes and folders (running programs are not restored)
- A settings panel behind the gear button
- Plays a sound (yours, if you like) and flashes the taskbar on the bell or when a long command finishes while you are elsewhere
- Search through the scrollback
- Glass title bar with acrylic blur (Windows 11) or background blur (macOS, KDE)
- Your own background image: press Ctrl+Shift+I, or hold Shift and drop a JPG or PNG on the window
- Pictures in the terminal (`imgcat photo.png`, iTerm2 inline image protocol)
- Shell picker, tab renaming and reordering; new tabs and panes open in the current folder
- Jump between prompts and copy the last command's output; a cursor trail
- Keyboard copy mode, and a drop-down window on a system-wide hotkey (not on Wayland)
- Shift+Enter for a new line, and the Kitty keyboard protocol for programs that ask for it
- AI agents can read and drive panes through MCP, off unless you turn it on
- Programming ligatures (`->`, `=>`, `!=`) with fonts that have them; `ligatures = false` turns them off
- Five themes, per-colour overrides, user-defined key bindings
- Nerd Font icons, colour emoji, CJK and Vietnamese text
- Animated welcome screen (`splash = false` to turn it off)

No background image ships with Terminarus; the default is none.

## Performance

![Memory, startup and output speed compared with other terminals](docs/benchmarks.png)

| Terminal | Start (ms) | Plain text (MB/s) | Colour (MB/s) | Vietnamese / CJK (MB/s) | Memory (MB) |
|---|---|---|---|---|---|
| **Terminarus** | 232 | 16.0 | 17.5 | 11.6 | **55** |
| Alacritty 0.17 | 546 | 15.9 | 16.1 | 10.1 | 74 |
| WezTerm 20240203 | 231 | 9.1 | 12.3 | 7.1 | 70 |
| Windows Terminal 1.25 | 213 | 144 | 36 | 62 | not measured |
| conhost | 106 | 23 | 3.7 | 17 | 7 |

Median of 5 runs at 120x30.

All numbers come from one Windows 11 laptop (i5-11400H), so treat it as a rough guide. Terminarus used the
integrated GPU; the other terminals used whatever Windows gave them. "Start" is the time until the program
inside the terminal begins running, not until the window is drawn. Memory for Windows Terminal could not be
separated from the instance already open. Terminarus is light, but prints large output far more slowly than
Windows Terminal.

## Download (Windows)

Get `terminarus-vX.Y.Z-windows-x64.zip` from the
[Releases page](https://github.com/HoangPhuc2703/Terminarus/releases), unzip it anywhere and run
`terminarus.exe`. Keep `conpty.dll` and `OpenConsole.exe` (Microsoft's ConPTY, MIT) beside it;
they make text output several times faster. The binary is not code-signed, so SmartScreen may warn on first launch
("More info" → "Run anyway"). Linux and macOS users build from source.

## Build

You need a recent stable [Rust](https://rustup.rs) (1.85 or newer is a safe choice).

```sh
git clone https://github.com/HoangPhuc2703/Terminarus.git
cd Terminarus
cargo build --release    # target/release/terminarus
cargo test
```

Linux also needs the development packages for xkbcommon, Wayland, X11 and OpenGL, e.g. on
Debian/Ubuntu: `libxkbcommon-dev libwayland-dev libx11-dev libgl1-mesa-dev`.

## Keys

| Keys | Action |
|---|---|
| Ctrl+Shift+T / Ctrl+Shift+W | new tab / close pane |
| Ctrl+Tab, Ctrl+Shift+Tab, Alt+1..9 | switch tabs |
| Ctrl+Shift+E / Ctrl+Shift+O | split right / split down |
| Ctrl+Shift+N | next pane |
| Ctrl+Shift+Z | zoom the current pane / restore |
| Ctrl+Shift+F | search the scrollback: Enter older, Shift+Enter newer, Esc close |
| Ctrl+click (Cmd+click on macOS) | open the link under the pointer (`http`, `https`, `mailto`) |
| Drag a divider | resize panes; double-click it to split evenly |
| Ctrl+Shift+C / Ctrl+Shift+V | copy / paste |
| Ctrl+= / Ctrl+- / Ctrl+0 | font bigger / smaller / reset |
| Shift+PageUp / PageDown | scroll history |
| Ctrl+Shift+I | choose a background image |
| Ctrl+Shift+B | remove background image |
| Ctrl+Shift+Up / Down | previous / next prompt |
| Ctrl+Shift+G | copy the last command's output |
| Ctrl+Shift+S | settings |
| Ctrl+Shift+M | new window |
| Ctrl+Shift+D | move the tab to a new window |
| Ctrl+Shift+K | keep the computer awake / stop |
| Ctrl+Shift+L, or right-click "+" | pick a shell for a new tab |
| Ctrl+Shift+R, or double-click a tab | rename it; drag tabs to reorder |
| Ctrl+Shift+Space | copy mode: move with arrows or `hjkl w b e 0 $ g G`, select with `v` `V` Ctrl+V, copy with `y`, leave with `q` |
| Shift+Enter | new line in prompts that support it (PowerShell, Claude Code) |
| Ctrl+, | open the config file |
| F11 | full screen |

On Windows, Ctrl+V also pastes (when the clipboard holds no text, the key is passed to the program, so
Claude Code can attach a picture) and Ctrl+C copies when text is selected.
On macOS, Cmd+T/W/C/V/D work too.

## Configuration

Press Ctrl+, to create and open `terminarus.toml`:

| OS | Location |
|---|---|
| Windows | `%APPDATA%\terminarus\` |
| Linux | `~/.config/terminarus/` |
| macOS | `~/Library/Application Support/terminarus/` |

All options are listed in [`terminarus.example.toml`](terminarus.example.toml).

```toml
theme = "tokyo-night"   # terminarus, catppuccin-mocha, tokyo-night, gruvbox, light

[font]
size = 12.0

[window]
opacity = 0.78
language = "en"         # welcome screen: en | vi

[background]
image = '/path/to/your/picture.jpg'
dim = 0.55

[keys]
"ctrl+alt+enter" = "split_right"
```

## File manager menu and drop-down window

- `terminarus --register-menu` adds "Open in Terminarus" to the right-click menu for the current
  user; `--unregister-menu` removes it. Run it again if you move the program.
  - Windows: Explorer (under "Show more options" on Windows 11).
  - Linux: GNOME Files (under "Scripts"), Nemo and Dolphin.
  - macOS: a Finder Quick Action.
- Set `hotkey` under `[quake]` to drop the window down from the top of the screen. This works on
  Windows, macOS and X11. Wayland does not let programs take global hotkeys.

## Pictures

`imgcat photo.png` (or `imgcat -w 40 photo.jpg`) draws the picture in the terminal. Other tools work if
they use the iTerm2 protocol; Kitty graphics and Sixel do not pass through the Windows console layer.

## AI agents

Terminarus can let an AI agent see your panes and work in them: read an error in one pane, run a
command in another, open a split for its own work, and tell you when it is done. It is **off** by
default. Turn it on in `terminarus.toml`:

```toml
[control]
access = "full"   # or "read" to only list and read panes
```

Then register the built-in MCP server with your agent. For Claude Code:

```sh
claude mcp add --scope user terminarus -- "C:\path\to\terminarus.exe" mcp
```

Tools: `list_panes`, `read_pane`, `run_command`, `send_text`, `send_keys`, `wait_for`,
`split_pane`, `open_tab`, `close_pane`, `notify`, `keep_awake`.

- A pane the agent just typed into shows an "AI" badge for a few seconds.
- It can only close panes it opened itself.
- With `full` access an agent can run any command as you. Keep your agent's permission prompts on.
- Whatever the agent reads from a pane is sent to its model provider, including anything secret on screen.

The server listens on `127.0.0.1` only and requires a random token stored in your user data folder.
To talk to it without MCP, send one JSON line `{"token": …, "method": "list", "params": {}}` to the
port written in `terminarus/control/<pid>.json`.

### A note for laptops with two GPUs (Windows)

Window transparency does not work on some NVIDIA setups, so by default Terminarus adds a
"power saving" entry for its own executable under Settings → System → Display → Graphics
(registry key `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`), and only if you have not
chosen one yourself. Set `gpu = "auto"` under `[window]` to disable this.

## Not there yet

Kitty graphics, Sixel, animated GIFs, a command palette, and the drop-down hotkey on Wayland.

## Credits

Terminal emulation and PTY handling come from
[`alacritty_terminal`](https://crates.io/crates/alacritty_terminal); windowing from `winit` and `glutin`.

## License

[Apache-2.0](LICENSE)
