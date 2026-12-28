<p align="center">
  <img src="src-tauri/icons/app-icon.svg" width="108" alt="DiskCleaner icon" />
</p>

<h1 align="center">DiskCleaner</h1>

<p align="center">
  Safe, native, telemetry-free Windows 10/11 disk cleaner built with <strong>Rust &amp; Tauri 2</strong>.
  <br />
  <a href="README.md"><strong>English</strong></a> · <a href="README.ru.md">🇷🇺 Русский</a>
</p>

<p align="center">
  <a href="https://github.com/Sherni888/DiskCleaner/actions/workflows/ci.yml"><img src="https://github.com/Sherni888/DiskCleaner/actions/workflows/ci.yml/badge.svg" alt="CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--only-1e7461.svg" alt="GPL-3.0-only License" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%20%2F%2011%20x64-362924.svg" alt="Windows 10/11 x64" />
  <img src="https://img.shields.io/badge/Tauri-2-75dac0.svg" alt="Tauri 2" />
  <img src="https://img.shields.io/badge/Rust-1.88%2B-e8ccb4.svg" alt="Rust 1.88+" />
</p>

---

## Screenshots

| Dark Theme | Cleaning Settings | Light Theme |
| :---: | :---: | :---: |
| ![DiskCleaner Dark](docs/screenshots/clean-dark.png) | ![DiskCleaner Settings](docs/screenshots/settings-dark.png) | ![DiskCleaner Light](docs/screenshots/clean-light.png) |

> *UI language is currently **Russian**; an English UI toggle is planned for `v1.1`.*

---

## Why DiskCleaner?

| Feature | DiskCleaner | CCleaner | Windows Storage Sense |
| --- | :---: | :---: | :---: |
| Open-source & auditable (`GPL-3.0`) | ✅ | ❌ | ❌ |
| Zero telemetry, ads, or bundled installers | ✅ | ❌ | ⚠️ Telemetry |
| Multi-drive cleanup (`C:`, `D:`, All) | ✅ | Partial | System drive focus |
| Steam / GPU shaders / Dev / IDE / Telegram caches | ✅ (22+ categories) | Limited | ❌ |
| Never touches Windows Registry | ✅ | ❌ Registry cleaner | ✅ |
| Installer size | **~1.7 MB** (NSIS) | ~60+ MB | Built-in |
| Parallel large-folder analyzer + app leftovers | ✅ | Paid / limited | Basic |

---

## Key Features

- **Multi-drive selection**: Scan and clean `C:`, any secondary fixed NTFS drive (`D:`, `E:`, etc.), or **all fixed drives at once**.
- **22+ cleanup categories across 6 groups**:
  - *System*: Temp files (`0 min / 1 h / 24 h` minimum age), Explorer thumbnails, crash dumps & WER, recent file traces.
  - *Browsers & Apps*: Chrome, Edge, Brave, Yandex, Vivaldi, Opera / Opera GX, Arc, Firefox family, Discord, VS Code, Cursor, Slack, Teams, OBS, CapCut, Telegram Desktop media cache.
  - *Games & GPU*: DirectX / NVIDIA (`LocalLow` included) / AMD / Intel / Mesa shader caches, Steam (`libraryfolders.vdf` multi-drive discovery), Epic, Battle.net, Riot, Unity, Unreal Engine DDC.
  - *Dev & Media*: npm, pnpm, Yarn, Bun, pip, uv, Cargo, Go, NuGet, Gradle, vcpkg, JetBrains, Android Studio, Visual Studio, Adobe Media, Blender.
  - *Deep System (Admin)*: Windows Update download cache, CBS/DISM/Panther/SetupAPI/Defender logs, `MEMORY.DMP`, driver installer remnants, font cache, Prefetch, and built-in `DISM /StartComponentCleanup` (WinSxS).
  - *Custom folders & exclusions*: Validated custom cache folders and strict exclusion rules.
- **Profiles & precision controls**: `Basic`, `Extended`, and `Maximum` presets, plus a slide-over settings drawer, search, group filters, and real-time progress reporting.
- **Large-folder analyzer**: Bounded multi-threaded disk scanner with smart container expansion (`Games`, `SteamLibrary` without double-counting, `Dev`, `AI`, etc.) and Recycle Bin removal.
- **Installed apps manager**: Launches official `.exe` and `.msi` (`msiexec.exe /x`) uninstallers and detects leftover cache folders in `AppData` / `ProgramData`.

---

## Safety Guarantees

| ✅ Cleaned (only when selected) | 🛡️ Never touched |
| --- | --- |
| Temp files, browser & app caches | `Documents`, `Desktop`, `Downloads`, `Pictures`, `Videos`, `Music`, `Saved Games` |
| GPU shaders, launcher, IDE & package manager caches | Steam games & saves (`steamapps\common`, `userdata`, `workshop`) |
| CBS/DISM/WER/Defender logs & crash dumps | `Program Files`, `Windows\Installer`, `Windows Defender\Quarantine`, Windows Registry |
| Recycle Bin (opt-in only) | Symlinks, NTFS junctions, offline files, and OneDrive cloud placeholders |
| Analyzer / leftover folders (via **Recycle Bin** only) | `.ssh`, `.gnupg`, `.aws`, `.kube`, UNC network paths, and NTFS ADS streams |

See [SECURITY.md](SECURITY.md) for the full threat model and vulnerability reporting instructions.

---

## Download & Install

Grab the latest release from [GitHub Releases](https://github.com/Sherni888/DiskCleaner/releases/latest):

- **`DiskCleaner_1.0.0_x64-setup.exe`** — NSIS installer (Russian & English wizard, per-user install without unnecessary UAC prompts).
- **`DiskCleaner_1.0.0_x64-portable.exe`** — standalone portable executable.
- **`SHA256SUMS.txt`** — SHA-256 checksums for every release binary.

Verify in PowerShell:

```powershell
Get-FileHash .\DiskCleaner_1.0.0_x64-setup.exe -Algorithm SHA256
```

> **Windows SmartScreen note:** Public builds are currently unsigned (no commercial EV code-signing certificate yet), so Windows may show an "Unknown publisher" prompt. Every release is built transparently in GitHub Actions from open GPLv3 source — verify `SHA256SUMS.txt` or build locally.

---

## Requirements

- **Windows 10 / 11 (x64)**
- **Microsoft Edge WebView2 Runtime** (installed automatically by the NSIS setup if missing)

## Build from Source

Requires **Node.js 22+**, **Rust 1.88+**, and **Visual Studio 2022 Build Tools** (Desktop development with C++ + Windows 11 SDK).

```powershell
npm ci
npm run tauri build --bundles nsis
```

Verification suite:

```powershell
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

---

## License & Attribution

Licensed under **[GNU GPL-3.0-only](LICENSE)**. Any distributed fork or modified binary must remain open-source under GPLv3 with full source code and preserve copyright notices. See [NOTICE](NOTICE) for brand and icon attribution rules.
