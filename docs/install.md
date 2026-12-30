# Install

How to install the Windows app and the `mandor` command, and how to move from an older version.

## Moving from 0.2–0.4

Version 0.1.1 sorts below those versions. Once published, run the
new Windows app setup manually once; an old updater will not offer it. For an MSI-installed
CLI, uninstall the old MSI first. Keep your data folder; do not launch an older build on
newer teams or provider settings. The new updater accepts newer signed 0.1.x builds only.
Until a 0.1.x build is published, build from source or explicitly pin the existing release
with `MANDOR_VERSION`; the default install scripts refuse a legacy Latest.

## Desktop app (Windows)

Download `mandor-dev_<version>_x64-setup.exe` from the
[latest release](https://github.com/kele-dev/mandor-dev/releases/latest) (under **Assets**)
and run it. The `mandor-cli-*.msi` file there is the `mandor` command for the terminal, not
the app. It
installs Mandor for your Windows user only, so it needs no admin rights and no Rust. It is
not code-signed yet, so SmartScreen warns the first time: choose **More info**, then
**Run anyway**. Afterwards, open **Mandor** from the Start menu or from the desktop
shortcut. The app itself is `%LOCALAPPDATA%\Mandor\mandor-dev.exe`. Mandor uses the coding CLIs on your computer. Setup brings none along; when Claude Code,
Codex or Antigravity is missing, **Install** shows its maker's own command and runs it after your click, in a terminal you see. It
asks for no admin rights, gives the installer no API key, and leaves the login to you, in the CLI itself. OpenCode and omp you
install yourself.

Once installed, Mandor tells you when a newer version is out: it looks at the latest GitHub
Release when it starts and every six hours, and shows **Mandor x.y.z is available** with
**Update now** and **Later**. **Update now** downloads the new setup program, checks its
signature, installs it with a progress bar and opens Mandor again; your shortcuts, Team and
settings stay. The last section of **Settings** checks on demand and shows what changed in the version you have.
Update notices start with 0.3.1: 0.3.0 and older must be updated by hand once, by installing
`mandor-dev_0.3.1_x64-setup.exe` or newer.

## The `mandor` command

One line, no Rust or build tools needed. The installer picks the build for your system,
checks its SHA-256 (and refuses a release without a checksum file), puts `mandor` on your
`PATH` and needs no admin rights. Until a 0.1.x release is published, set `MANDOR_VERSION` first, for
example to `v0.3.1`; without it the installer stops.

```sh
# macOS, Linux
curl -fsSL https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.sh | sh
```

```powershell
# Windows, PowerShell
powershell -ExecutionPolicy Bypass -c "irm https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.ps1 | iex"
```

```bat
:: Windows, cmd
curl.exe -fsSL https://raw.githubusercontent.com/kele-dev/mandor-dev/main/install/install.ps1 -o "%TEMP%\mandor-install.ps1" && powershell -NoProfile -ExecutionPolicy Bypass -File "%TEMP%\mandor-install.ps1"
```

What it prints:

```text
     .---.      mandor installer
   _/_____\_    one CLI gives the orders, the others do the work
     (o o)      github.com/kele-dev/mandor-dev
    /|_-_|\

> detected macOS (aarch64-apple-darwin)
> latest release: v0.1.1
> downloading mandor-cli-aarch64-apple-darwin.tar.xz
> checksum verified
> installed ~/.local/bin/mandor
> added ~/.local/bin to PATH in ~/.zshrc
! open a new terminal, or run: . ~/.zshrc

ready. run 'mandor' to get started.
```

| Variable | Default | Meaning |
| --- | --- | --- |
| `MANDOR_VERSION` | latest 0.1.x release marked Latest | Explicit tag to install, for example `v0.1.1` |
| `MANDOR_INSTALL_DIR` | `~/.local/bin`, or `%LOCALAPPDATA%\Programs\mandor\bin` on Windows | Where the binary goes |
| `MANDOR_NO_MODIFY_PATH` | unset | Leave your shell profile or user `PATH` alone |
| `GITHUB_TOKEN` / `GH_TOKEN` | `gh auth token` if `gh` is signed in | Optional; only helps when the GitHub API rate limit is hit |

Other ways:

- **Windows MSI:** download `mandor-cli-x86_64-pc-windows-msvc.msi` from the
  [latest release](https://github.com/kele-dev/mandor-dev/releases/latest) and run it. It
  installs `mandor.exe` and adds it to `PATH`.
- **By hand:** download the `.zip` (Windows) or `.tar.xz` (macOS, Linux) for your system from
  the release, unpack it and put `mandor` on your `PATH`. On macOS, run
  `xattr -d com.apple.quarantine mandor` once, because a browser download of an unsigned
  binary is blocked.

The binaries are not code-signed yet, so Windows SmartScreen may warn the first time the MSI
runs ("More info", then "Run anyway").

To build from source instead (Rust 1.89 or newer; on Windows also the Visual Studio C++
Build Tools):

```sh
git clone https://github.com/kele-dev/mandor-dev
cd mandor-dev
cargo install --locked --path crates/mandor-cli
```

## Moving from Dalang or Sasori

If you installed Dalang CLI v0.1.0 (`dalang`) or built Sasori CLI (`sasori`) from source:

1. **Install `mandor`** as in [The `mandor` command](#the-mandor-command). On Windows the `mandor-cli` MSI uses the same upgrade
   code as the Dalang and Sasori MSIs, so installing it removes the old MSI install and its
   `PATH` entry.
2. **Remove the old binary** if you used a one-line installer or `cargo install`:
   `rm ~/.local/bin/dalang` (or `sasori`) on macOS and Linux, or delete
   `%LOCALAPPDATA%\Programs\dalang` (or `sasori`) and its entry in your user `PATH` on
   Windows. After `cargo install`, run `cargo uninstall dalang-cli` (or `sasori-cli`).
3. **Register the MCP server again** under the new name:

   ```sh
   claude mcp remove dalang   # or: claude mcp remove sasori
   claude mcp add mandor -- mandor mcp
   codex mcp remove dalang    # or: codex mcp remove sasori
   codex mcp add mandor -- mandor mcp
   ```

4. **Rename your environment variables** from `DALANG_*` or `SASORI_*` to `MANDOR_*` (for
   example `SASORI_EXPERIMENTAL` becomes `MANDOR_EXPERIMENTAL`). The old names are not read.
5. **Your task history moves by itself.** The first time `mandor` runs without
   `MANDOR_DATA_DIR`, it moves the Sasori data folder, or the Dalang one if there is no
   Sasori folder, to the Mandor data folder. It only does this while the Mandor folder does
   not exist yet, and if the move fails it leaves the old folder where it is.

   | System | Old folders | New folder |
   | --- | --- | --- |
   | Windows | `%LOCALAPPDATA%\kele\sasori\data`, `%LOCALAPPDATA%\kele\dalang\data` | `%LOCALAPPDATA%\kele\mandor\data` |
   | macOS | `~/Library/Application Support/dev.kele.sasori`, `.../dev.kele.dalang` | `~/Library/Application Support/dev.kele.mandor` |
   | Linux | `~/.local/share/sasori`, `~/.local/share/dalang` | `~/.local/share/mandor` |

6. **The desktop app (v0.1.x, for example v0.1.1)** comes as a per-user setup program
   (`mandor-dev_<version>_x64-setup.exe`), not an MSI. If an old Dalang, Sasori or Mandor
   CLI MSI is still installed, remove it first in **Settings > Apps > Installed apps**
   (look for `dalang-cli`, `sasori-cli` or `mandor-cli`, then **Uninstall**), so two
   copies of the command are not on your `PATH`.
