<div align="center">
  <img src="docs/app-icon.png" alt="RScriptoBox" width="88" height="88" />
  <h1>RScriptoBox</h1>
  <p>A Windows script workspace · Organize, configure and run interactively</p>
  <p>
    <img alt="Rust" src="https://img.shields.io/badge/Rust-2021_Edition-CE422B" />
    <img alt="Tauri" src="https://img.shields.io/badge/Tauri-2-24C8DB" />
    <img alt="Vue" src="https://img.shields.io/badge/Vue-3-42B883" />
    <img alt="Platform" src="https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-7856C7" />
    <img alt="Project License" src="https://img.shields.io/badge/License-Unlicense-0F766E" />
  </p>
  <p>by <a href="https://github.com/rurikacy">Rurikacy</a> · <a href="README.md">简体中文</a></p>
  <p><a href="#-screenshots">Screenshots</a> · <a href="#-quick-start">Quick start</a> · <a href="#-building-from-source">Build</a> · <a href="SUPPORT.md">Support</a></p>
</div>

---

## 📖 Introduction

**RScriptoBox** is built with Rust, Tauri 2 and Vue 3 to manage CMD / BAT, PowerShell and Python scripts in one workspace. Import a workspace copy, bind an explicit interpreter, configure arguments and working directories, then run scripts in an interactive terminal and review their history.

The application has a compact charcoal interface with purple accents and ships as a portable directory. Release users do not need Rust or Node.js; script interpreters and WebView2 are separate prerequisites. The current application UI is in Simplified Chinese; documentation is available in Chinese and English.

## 🖼️ Screenshots

<p align="center">
  <img src="docs/screenshots/script-library.png" alt="Script library with filters and configuration controls" width="1120" />
</p>

<table>
  <tr><th>Tasks and logs</th><th>Runtime center</th></tr>
  <tr>
    <td><img src="docs/screenshots/tasks-and-logs.png" alt="View execution tasks and interactive terminal logs" width="560" /></td>
    <td><img src="docs/screenshots/runtime-center.png" alt="Detect and manage CMD, PowerShell and Python interpreters" width="560" /></td>
  </tr>
  <tr><th>Run history</th><th>Preferences</th></tr>
  <tr>
    <td><img src="docs/screenshots/run-history.png" alt="Filter execution records and inspect status, duration and exit codes" width="560" /></td>
    <td><img src="docs/screenshots/settings.png" alt="Configure execution preferences, manage logs, back up data and clean up script copies" width="560" /></td>
  </tr>
</table>

## ✨ Features

| Feature | Description |
| --- | --- |
| **Script library** | Import or drop `.cmd`, `.bat`, `.ps1` and `.py`; search, filter, tag, favorite, and switch between cards and lists. |
| **Workspace copies** | Import into `data/scripts/<ID>/`; execution and editing use the copy, which survives deletion of the original entry file. |
| **Execution settings** | Bind interpreters and configure arguments, working directories, environment variables, timeouts, success exit codes and per-script child process management (enabled by default). |
| **Interactive terminal** | ConPTY + xterm.js supports typing, `input()`, `Read-Host`, `pause` and Ctrl+C; a separate system console is also available. |
| **Runtime center** | Detect or register interpreters; review installation plans for Python / PowerShell 7 and recheck after installation. |
| **Python dependencies** | Create an isolated venv and explicitly select a `requirements.txt` to install. |
| **Tasks and history** | View live output, status, duration and exit codes; replay or export logs and stop managed process trees. |
| **Display and data** | Default 16px text, selectable 14 / 16 / 18 / 20px sizes and DPI scaling; complete ZIP packages, database backups, script copy cleanup and recovery. |

## 📥 Quick Start

1. Download `RScriptoBox-0.4.0-windows-x64-portable.zip` from [Releases](https://github.com/rurikacy/RScriptoBox/releases/latest); ZIPs are not stored in the source tree.
2. Extract to a writable local directory. Keep `portable.flag` beside `RScriptoBox.exe`, then launch the executable.
3. Open **环境中心** (Runtime center) to detect interpreters, review an installation plan, or register an interpreter path manually.
4. Add a script in **脚本库** (Script library), bind a runtime in **配置** (Configure), then select **运行脚本** (Run script).
5. Try `examples/interactive.py`, `interactive.ps1` or `interactive.cmd` to explore interactive input.

**Requires Windows 10 22H2 / Windows 11 x64 and [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/).** WebView2, Python and PowerShell 7 are not bundled. The application is unsigned. Local validation covers Windows 10; Windows 11 still needs testing on a real device. See the [validation record](docs/verification.md) (Chinese).

CMD and Windows PowerShell 5.1 are system components; the application detects but does not replace them. Installation uses WinGet or the official Python Install Manager. Plans show sources and possible system interaction; UAC, network access and enterprise policies can affect completion.

## 🧭 Usage and Portability

### Execution and input

Enter arguments separately; empty arguments are preserved. A script needs trust confirmation before its first run and after content changes. Click the built-in terminal to type. Ctrl+C is handled by the script; **强制停止** (Force stop) terminates the managed process tree. Select **返回实时** (Return to live) before typing while viewing a running task's saved log.

The terminal uses UTF-8 and merges stdout / stderr. Exported logs retain terminal control sequences; the copy button provides plain text from the screen and scrollback buffer. Password hiding depends on the script's input method, and ordinary input echo may be recorded in logs.

Disable **子进程随任务托管** (Manage child processes with task) in each script's **执行配置** (Execution settings) when launching persistent applications such as Explorer. Only the root script is awaited; stop, timeout and application exit do not clean up child processes through the task Job. Children sharing the built-in terminal may still exit when it closes; use a separate window or detach from the terminal for persistent processes. Existing configurations keep child process management enabled.

### Workspace copies

Import copies the entry script only, not neighboring resources or dependencies. Use **打开所在目录** (Open containing folder) to place related files next to the copy; this folder is the default working directory. Changes to the original do not synchronize automatically. **重新导入副本** (Reimport copy) creates a new version and retains the old copy. Deletion defaults to removing the record only, with independent checkboxes for workspace copies, originals and history/logs. Preferences can clean up retained copies or recover scripts.

### Upgrading and moving

- **Upgrade on the same device:** finish tasks/installations, exit every instance and back up the entire old directory. Replace the EXE in place, keeping `portable.flag` and all of `data` to avoid moving venvs. Alternatively, copy the entire old `data` beside a new installation's EXE before first launch; do not merge separate existing data directories.
- **Move devices (recommended ZIP method):** upgrade v0.2.0 to v0.4.0 first. Use **偏好设置 → 导出数据包** (Preferences → Export data package) on the source, save outside `data`, then import in v0.4.0 on the destination. Import replaces destination data rather than merging; it saves a complete ZIP backup beside `data` first.
- **After migration:** detect/register interpreters again, rebind as needed and recreate Python venvs. ZIP import restores original entries under `data/originals` and clears external working directories. Review absolute path arguments and copy external associated resources separately. Confirm script trust again before first execution.
- **Direct copy alternative:** exit both applications and copy the entire portable directory, including all of `data`. Originals/resources outside `data` are not collected; interpreters, external paths and venvs still need configuration.
- **Older data and backups:** the old database is backed up and upgraded to schema 3. Do not open upgraded data with v0.2.0; downgrading requires the complete pre-upgrade directory backup. Database backups contain settings and records only and do not replace full `data` or ZIP backups.

See the [bilingual v0.4.0 release notes](docs/releases/v0.4.0.md) for full steps and changes. Packages may contain sensitive script/log content; store them securely.

Without `portable.flag`, a standalone EXE uses the current user's application data directory by default; `--portable` also enables portable mode. See [Support](SUPPORT.md) for troubleshooting and database recovery.

## 🔧 Building from Source

Requires Windows, Rust stable with the MSVC toolchain, Visual Studio C++ Build Tools / Windows SDK, Node.js 24 and WebView2. `package-lock.json` and `src-tauri/Cargo.lock` pin npm and Rust dependencies.

```powershell
npm ci
npm run tauri dev

# Checks and tests
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --lib -- --test-threads=1
cargo test --manifest-path tests/runner/Cargo.toml -- --test-threads=1

# Portable application and SHA256; process tests need the relevant interpreters
pwsh -File scripts/package-portable.ps1
```

Outputs go to `release/`. Frontend assets are embedded in the EXE; release users do not need a development server. Browser previews use sample data and cannot perform desktop operations. After dependency updates, run `node scripts/generate-notices.mjs` to refresh license notices.

## 🗂️ Project Structure

```text
RScriptoBox/
├── src/                       # Vue interface and interactive terminal
├── src-tauri/                 # Rust backend, Windows processes and storage
├── examples/                  # Basic and interactive samples
├── tests/runner/              # Native Windows process tests
├── scripts/                   # Build, packaging and license inventory generation
├── docs/                      # Requirements, design, validation, images and licenses
├── .github/                   # CI and issue / PR templates
├── README.md / README_EN.md
├── LICENSE / THIRD-PARTY-NOTICES.txt
└── CONTRIBUTING.md / SECURITY.md / SUPPORT.md
```

## ⚠️ Boundaries and Compatibility

- This is a manager for trusted scripts, **not a sandbox**. Scripts inherit the application's privileges. Review scripts and use elevation only when needed.
- CMD paths and arguments use a conservative character set; parentheses, percent signs, exclamation marks, quotes and other unsupported characters are rejected explicitly. Scripts can read complex input from a configuration file.
- The application does not permanently change PowerShell execution policy. RemoteSigned or Bypass can be explicitly selected for a single process; enterprise group policy still takes precedence.
- Installers may continue outside the application; cancellation does not guarantee rollback. Force-stopping scripts may interrupt writes.
- The [validation record](docs/verification.md) lists completed checks and untested scenarios; it does not certify every system or display configuration.

## 🤝 Contributing and Feedback

Read [Contributing](CONTRIBUTING.md), the [Code of Conduct](CODE_OF_CONDUCT.md) and [Support](SUPPORT.md). Use [Issues](https://github.com/rurikacy/RScriptoBox/issues) for feedback. Follow the [Security policy](SECURITY.md) for vulnerabilities; do not post sensitive scripts or logs publicly.

[Requirements](docs/requirements.md) · [Technical design](docs/design.md) · [Release preparation](GITHUB_PREPARATION.md) (Chinese)

## 📄 License

Project-owned source, documentation and application icons use [The Unlicense](LICENSE). Third-party libraries, UI icons and dependency materials retain their own licenses; the project's public-domain dedication does not replace them. Sources, versions and original license texts are in [Third-party notices](THIRD-PARTY-NOTICES.txt) and the [dependency license inventory](docs/licenses/dependencies.txt). External interpreters, installers and WebView2 are not distributed in this portable package.
