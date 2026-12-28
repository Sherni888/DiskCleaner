# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-28

### Added
- Native Windows 10/11 desktop app built on **Tauri 2**, **Rust (edition 2024)**, and **React 19**.
- Multi-drive selection (`C:`, secondary NTFS drives, and `Все диски`) across cleanup and disk analysis.
- 22 built-in cleanup categories across 6 groups (system Temp/dumps/logs, browsers including Opera/Opera GX/Arc, apps & Telegram media cache, GPU shaders & game launchers/engines, package managers & dev caches, IDE/3D media caches, Windows Update & WinSxS DISM maintenance) plus validated custom folders and exclusions.
- Cleaning profiles (`Базовая`, `Расширенная`, `Максимум`), configurable Temp age (`0 min / 1 h / 24 h`), slide-over settings drawer, group/search filters, and real-time progress events.
- Parallel disk analyzer («Крупные папки») with container expansion (Games, SteamLibrary without double-counting, Dev, AI) and safe Recycle Bin removal.
- Installed applications manager («Программы») with official uninstaller launcher (`.exe` & `.msi`) and AppData/ProgramData cache leftover detection.
- Bespoke warm espresso, champagne, and forest-emerald brand icon (`app-icon.svg` + `favicon.svg`) and matching Dark/Light themes.
- Strict fail-closed protection for Known Folders, Steam libraries, Defender Quarantine, `.ssh`/`.gnupg`/`.aws`/`.kube`, symlinks/junctions, OneDrive placeholders, UNC/ADS paths, and Cyrillic root paths.
- Automated Windows CI (`tsc`, `vite build`, `cargo test`, `cargo clippy -- -D warnings`) and tagged release workflow (NSIS installer + portable `.exe` + `SHA256SUMS.txt`).
