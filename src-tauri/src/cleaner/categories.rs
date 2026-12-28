use super::paths::{
    dedup_on_drive, has_reparse_ancestor, is_drive_root, is_on_drive, is_protected_path,
    local_app_data, local_app_data_low, overlaps_sensitive, program_data, roaming_app_data,
    user_profile, validate_custom_path, windows_dir,
};
use super::steam::{steam_installs_on_drive, steam_libraries_on_drive};
use super::walk::{NameFilter, RootSpec};
use crate::disk::DriveTarget;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SafetyLevel {
    Safe,
    Rebuild,
    Caution,
}

impl SafetyLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            SafetyLevel::Safe => "safe",
            SafetyLevel::Rebuild => "rebuild",
            SafetyLevel::Caution => "caution",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryScope {
    SystemDriveOnly,
    DriveUniversal,
    EnvAndProfile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryKind {
    Walk,
    RecycleBin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CleanOptions {
    pub temp_min_age_minutes: u64,
    pub include_dev_caches: bool,
    pub include_ide_creative_caches: bool,
    pub include_game_caches: bool,
    pub include_messenger_caches: bool,
    pub include_deep_system: bool,
    pub include_recycle_bin: bool,
    pub include_traces: bool,
    pub include_prefetch: bool,
    pub custom_paths: Vec<String>,
    pub excluded_paths: Vec<String>,
}

impl Default for CleanOptions {
    fn default() -> Self {
        Self {
            temp_min_age_minutes: 60,
            include_dev_caches: false,
            include_ide_creative_caches: false,
            include_game_caches: true,
            include_messenger_caches: false,
            include_deep_system: true,
            include_recycle_bin: false,
            include_traces: false,
            include_prefetch: false,
            custom_paths: Vec::new(),
            excluded_paths: Vec::new(),
        }
    }
}

impl CleanOptions {
    pub fn temp_min_age(&self) -> Option<Duration> {
        let clamped = self.temp_min_age_minutes.min(43_200);
        if clamped == 0 {
            None
        } else {
            Some(Duration::from_secs(clamped * 60))
        }
    }

    pub fn excluded_pathbufs(&self) -> Vec<PathBuf> {
        self.excluded_paths
            .iter()
            .map(|s| s.trim().trim_matches('"'))
            .filter(|s| !s.is_empty())
            .map(|s| super::paths::normalize(&PathBuf::from(s)))
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct CategoryDef {
    pub id: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub group: &'static str,
    pub default_on: bool,
    pub requires_admin: bool,
    pub scope: CategoryScope,
    pub safety: SafetyLevel,
    pub kind: CategoryKind,
}

pub fn definitions() -> Vec<CategoryDef> {
    vec![
        // Система
        CategoryDef {
            id: "user_temp",
            title: "Временные файлы",
            description: "Содержимое папок Temp текущего пользователя и диска с учётом выбранного возраста файлов",
            group: "Система",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::DriveUniversal,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "thumbnails",
            title: "Кэш миниатюр",
            description: "Файлы thumbcache и iconcache Проводника Windows",
            group: "Система",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "crash_dumps",
            title: "Дампы и отчёты",
            description: "Пользовательские crash dump и отчёты об ошибках WER",
            group: "Система",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "recycle_bin",
            title: "Корзина",
            description: "Корзина Windows на выбранном диске. Удаляется без возможности восстановления",
            group: "Система",
            default_on: false,
            requires_admin: false,
            scope: CategoryScope::DriveUniversal,
            safety: SafetyLevel::Caution,
            kind: CategoryKind::RecycleBin,
        },
        CategoryDef {
            id: "app_traces",
            title: "Следы приложений",
            description: "Списки недавних документов и jump lists. Сами файлы на диске не удаляются",
            group: "Система",
            default_on: false,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Caution,
            kind: CategoryKind::Walk,
        },
        // Браузеры и приложения
        CategoryDef {
            id: "browser_cache",
            title: "Кэш браузеров",
            description: "Cache, Code Cache, GPUCache и Service Worker для Chrome, Edge, Brave, Yandex, Opera, Vivaldi, Arc и Firefox. Пароли и cookies не трогаются",
            group: "Браузеры и приложения",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "inet_cache",
            title: "Кэш Windows INet",
            description: "Временные интернет-файлы текущего пользователя",
            group: "Браузеры и приложения",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "app_caches",
            title: "Кэш приложений",
            description: "Кэш и логи Discord, VS Code, Cursor, Windsurf, Slack, Notion, Figma, Obsidian, Teams, Spotify (только браузерный кэш), OBS, Zoom, Roblox и CapCut",
            group: "Браузеры и приложения",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "messenger_cache",
            title: "Медиа-кэш Telegram",
            description: "Кэш изображений и видео Telegram Desktop (tdata\\user_data\\cache и media_cache). Сессия не трогается, медиа снова подтянутся из облака",
            group: "Браузеры и приложения",
            default_on: false,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        // Игры и GPU
        CategoryDef {
            id: "shader_cache",
            title: "Кэш шейдеров GPU",
            description: "Кэш DirectX, NVIDIA (включая LocalLow), AMD, Intel и Mesa. Игры соберут шейдеры снова при запуске",
            group: "Игры и GPU",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "game_launcher_caches",
            title: "Кэш игровых лаунчеров",
            description: "Веб-кэш, логи и дампы Steam, Epic Games, Battle.net, Riot, EA Desktop, Ubisoft и GOG. Сами игры и сохранения не трогаются",
            group: "Игры и GPU",
            default_on: true,
            requires_admin: false,
            scope: CategoryScope::DriveUniversal,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "game_shader_downloads",
            title: "Шейдеры и кэш движков",
            description: "Steam shadercache, старые temp/downloading в библиотеках Steam на всех дисках, а также кэш Unity и Unreal DerivedDataCache",
            group: "Игры и GPU",
            default_on: false,
            requires_admin: false,
            scope: CategoryScope::DriveUniversal,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        // Разработка и медиа
        CategoryDef {
            id: "dev_pkg_caches",
            title: "Кэши пакетных менеджеров",
            description: "npm, pnpm, Yarn, Bun, electron, node-gyp, pip, uv, Poetry, Cargo registry, Rustup downloads, Go build/mod, NuGet, Gradle и vcpkg",
            group: "Разработка и медиа",
            default_on: false,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "ide_creative_caches",
            title: "IDE, 3D и медиа-кэш",
            description: "Кэши и логи JetBrains, Android Studio, Visual Studio ComponentModelCache, Adobe Media/Peak Cache и Blender Local Cache",
            group: "Разработка и медиа",
            default_on: false,
            requires_admin: false,
            scope: CategoryScope::EnvAndProfile,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        // Глубокая очистка (Админ)
        CategoryDef {
            id: "windows_temp",
            title: "Temp Windows",
            description: "Системная папка C:\\Windows\\Temp с учётом выбранного возраста файлов",
            group: "Глубокая очистка",
            default_on: true,
            requires_admin: true,
            scope: CategoryScope::SystemDriveOnly,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "delivery_opt",
            title: "Delivery Optimization",
            description: "Кэш оптимизации доставки обновлений Windows (NetworkService и Win11)",
            group: "Глубокая очистка",
            default_on: true,
            requires_admin: true,
            scope: CategoryScope::SystemDriveOnly,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "system_dumps",
            title: "Системные дампы",
            description: "Минидампы, LiveKernelReports и файл BSOD-дампа C:\\Windows\\MEMORY.DMP",
            group: "Глубокая очистка",
            default_on: true,
            requires_admin: true,
            scope: CategoryScope::SystemDriveOnly,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "system_logs",
            title: "Системные логи и WER",
            description: "Логи CBS/DISM/MoSetup/WindowsUpdate, Panther (*.log/*.etl), setupapi.*.log, системный WER и журналы Defender",
            group: "Глубокая очистка",
            default_on: true,
            requires_admin: true,
            scope: CategoryScope::SystemDriveOnly,
            safety: SafetyLevel::Safe,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "windows_update",
            title: "Загрузки Windows Update",
            description: "Кэш скачанных обновлений в SoftwareDistribution\\Download",
            group: "Глубокая очистка",
            default_on: false,
            requires_admin: true,
            scope: CategoryScope::SystemDriveOnly,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "driver_installers",
            title: "Установщики драйверов",
            description: "Кэш и старые распакованные дистрибутивы NVIDIA/AMD. Установленные драйверы в DriverStore не трогаются",
            group: "Глубокая очистка",
            default_on: false,
            requires_admin: true,
            scope: CategoryScope::DriveUniversal,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "font_cache",
            title: "Кэш шрифтов Windows",
            description: "Служебные *.dat файлы FontCache. Система пересоздаст их автоматически",
            group: "Глубокая очистка",
            default_on: false,
            requires_admin: true,
            scope: CategoryScope::SystemDriveOnly,
            safety: SafetyLevel::Rebuild,
            kind: CategoryKind::Walk,
        },
        CategoryDef {
            id: "prefetch",
            title: "Кэш запуска Prefetch",
            description: "Файлы *.pf в C:\\Windows\\Prefetch. Первые запуски программ могут временно замедлиться",
            group: "Глубокая очистка",
            default_on: false,
            requires_admin: true,
            scope: CategoryScope::SystemDriveOnly,
            safety: SafetyLevel::Caution,
            kind: CategoryKind::Walk,
        },
        // Пользовательские
        CategoryDef {
            id: "custom_paths",
            title: "Свои папки кэша",
            description: "Папки, добавленные пользователем вручную в настройках. Системные и личные каталоги защищены",
            group: "Пользовательские",
            default_on: false,
            requires_admin: false,
            scope: CategoryScope::DriveUniversal,
            safety: SafetyLevel::Caution,
            kind: CategoryKind::Walk,
        },
    ]
}

pub fn category_enabled_by_options(def: &CategoryDef, opts: &CleanOptions) -> bool {
    match def.id {
        "dev_pkg_caches" => opts.include_dev_caches,
        "ide_creative_caches" => opts.include_ide_creative_caches,
        "game_launcher_caches" | "game_shader_downloads" => opts.include_game_caches,
        "messenger_cache" => opts.include_messenger_caches,
        "recycle_bin" => opts.include_recycle_bin,
        "app_traces" => opts.include_traces,
        "prefetch" => opts.include_deep_system && opts.include_prefetch,
        "windows_temp"
        | "delivery_opt"
        | "system_dumps"
        | "system_logs"
        | "windows_update"
        | "driver_installers"
        | "font_cache" => opts.include_deep_system,
        "custom_paths" => !opts.custom_paths.is_empty(),
        _ => true,
    }
}

fn push_env_path(out: &mut Vec<PathBuf>, key: &str, suffix: &[&str]) {
    if let Some(val) = std::env::var_os(key) {
        let mut p = PathBuf::from(val);
        for part in suffix {
            p.push(part);
        }
        out.push(p);
    }
}

fn push_subdirs_matching(base: &Path, child_names: &[&str], out: &mut Vec<PathBuf>) {
    if has_reparse_ancestor(base) || !base.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if has_reparse_ancestor(&p) || !p.is_dir() {
            continue;
        }
        for sub in child_names {
            let candidate = p.join(sub);
            if !has_reparse_ancestor(&candidate) && candidate.is_dir() {
                out.push(candidate);
            }
        }
    }
}

fn push_prefix_subdirs(base: &Path, prefixes: &[&str], out: &mut Vec<PathBuf>) {
    if has_reparse_ancestor(base) || !base.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if has_reparse_ancestor(&p) || !p.is_dir() {
            continue;
        }
        if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
            let lower = name.to_ascii_lowercase();
            if prefixes.iter().any(|pref| lower.starts_with(pref)) {
                out.push(p);
            }
        }
    }
}

fn push_chromium_family(user_data: &Path, out: &mut Vec<PathBuf>) {
    if !user_data.is_dir() || has_reparse_ancestor(user_data) {
        return;
    }
    for top in [
        "ShaderCache",
        "GrShaderCache",
        "GraphiteDawnCache",
        r"Crashpad\reports",
    ] {
        out.push(user_data.join(top));
    }
    // Opera Stable / Opera GX Stable place caches directly under the user_data folder
    if user_data.join("Cache").is_dir() {
        for sub in [
            "Cache",
            "Code Cache",
            "GPUCache",
            "Media Cache",
            r"Service Worker\ScriptCache",
            r"Service Worker\CacheStorage",
        ] {
            out.push(user_data.join(sub));
        }
    }
    let Ok(entries) = fs::read_dir(user_data) else {
        return;
    };
    for entry in entries.flatten() {
        let profile = entry.path();
        if !profile.is_dir() || has_reparse_ancestor(&profile) {
            continue;
        }
        let Some(name) = profile.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let is_profile = name == "Default" || name.starts_with("Profile ") || name == "Guest Profile";
        if !is_profile {
            continue;
        }
        for sub in [
            "Cache",
            "Code Cache",
            "GPUCache",
            "GrShaderCache",
            "GraphiteDawnCache",
            "DawnGraphiteCache",
            "DawnWebGPUCache",
            "Media Cache",
            r"Service Worker\ScriptCache",
            r"Service Worker\CacheStorage",
        ] {
            out.push(profile.join(sub));
        }
    }
}

fn push_gecko_family(profiles_root: &Path, out: &mut Vec<PathBuf>) {
    push_subdirs_matching(
        profiles_root,
        &["cache2", "startupCache", "thumbnails", "shader-cache", "jumpListCache"],
        out,
    );
}

fn push_safe_paths(raw: Vec<PathBuf>, drive: &str, out: &mut Vec<RootSpec>, min_age: Option<Duration>) {
    for path in dedup_on_drive(raw, drive) {
        if is_drive_root(&path) || is_protected_path(&path) || overlaps_sensitive(&path) {
            continue;
        }
        out.push(RootSpec::recursive(path, min_age));
    }
}

pub fn resolve_roots(id: &str, target: &DriveTarget, opts: &CleanOptions) -> Vec<RootSpec> {
    let drive = target.drive.as_str();
    let local = local_app_data().ok();
    let low = local_app_data_low().ok();
    let roaming = roaming_app_data().ok();
    let home = user_profile().ok();
    let pd = program_data().ok();
    let win = windows_dir();
    let temp_age = opts.temp_min_age();

    let mut specs = Vec::new();
    match id {
        "user_temp" => {
            let mut raw = Vec::new();
            if let Some(ref l) = local {
                raw.push(l.join("Temp"));
            }
            push_env_path(&mut raw, "TEMP", &[]);
            push_env_path(&mut raw, "TMP", &[]);
            raw.push(target.root.join("Temp"));
            raw.push(target.root.join("tmp"));
            push_safe_paths(raw, drive, &mut specs, temp_age);
        }
        "thumbnails" => {
            if let Some(ref l) = local {
                let p = l.join(r"Microsoft\Windows\Explorer");
                if is_on_drive(&p, drive) {
                    specs.push(RootSpec {
                        path: p,
                        filter: NameFilter::ThumbCache,
                        min_age: None,
                        max_depth: Some(1),
                        remove_empty_dirs: false,
                        protect_descendants: false,
                    });
                }
            }
        }
        "crash_dumps" => {
            let mut raw = Vec::new();
            if let Some(ref l) = local {
                raw.push(l.join("CrashDumps"));
                raw.push(l.join("CrashReportClient"));
                raw.push(l.join(r"Microsoft\Windows\WER\ReportArchive"));
                raw.push(l.join(r"Microsoft\Windows\WER\ReportQueue"));
                raw.push(l.join(r"Microsoft\Windows\WER\Temp"));
            }
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "app_traces" => {
            if let Some(ref r) = roaming {
                let p = r.join(r"Microsoft\Windows\Recent");
                if is_on_drive(&p, drive) {
                    specs.push(RootSpec::recursive(p, None));
                }
            }
        }
        "browser_cache" => {
            let mut raw = Vec::new();
            if let Some(ref l) = local {
                for rel in [
                    r"Google\Chrome\User Data",
                    r"Google\Chrome Beta\User Data",
                    r"Google\Chrome SxS\User Data",
                    r"Microsoft\Edge\User Data",
                    r"Microsoft\Edge Beta\User Data",
                    r"BraveSoftware\Brave-Browser\User Data",
                    r"Yandex\YandexBrowser\User Data",
                    r"Vivaldi\User Data",
                    r"Chromium\User Data",
                    r"Opera Software\Opera Stable",
                    r"Opera Software\Opera GX Stable",
                ] {
                    push_chromium_family(&l.join(rel), &mut raw);
                }
                let packages = l.join("Packages");
                if packages.is_dir()
                    && !has_reparse_ancestor(&packages)
                    && let Ok(entries) = fs::read_dir(&packages)
                {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("TheBrowserCompany.Arc_") {
                            push_chromium_family(
                                &entry.path().join(r"LocalCache\Local\Arc\User Data"),
                                &mut raw,
                            );
                        }
                    }
                }
                for rel in [
                    r"Mozilla\Firefox\Profiles",
                    r"LibreWolf\Profiles",
                    r"Waterfox\Profiles",
                    r"Floorp\Profiles",
                    r"Zen\Profiles",
                ] {
                    push_gecko_family(&l.join(rel), &mut raw);
                }
            }
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "inet_cache" => {
            if let Some(ref l) = local {
                let p = l.join(r"Microsoft\Windows\INetCache");
                if is_on_drive(&p, drive) {
                    specs.push(RootSpec::recursive(p, None));
                }
            }
        }
        "app_caches" => {
            let mut raw = Vec::new();
            let electron_subs = [
                "Cache",
                "Code Cache",
                "GPUCache",
                "CachedData",
                "DawnGraphiteCache",
                "DawnWebGPUCache",
                "ShaderCache",
                "logs",
                r"Crashpad\reports",
            ];
            if let Some(ref r) = roaming {
                for app in [
                    "discord",
                    "discordptb",
                    "discordcanary",
                    "Code",
                    "Code - Insiders",
                    "Cursor",
                    "Windsurf",
                    "VSCodium",
                    "Slack",
                    "Notion",
                    "Figma",
                    "obsidian",
                    "Postman",
                    "Claude",
                ] {
                    let base = r.join(app);
                    for sub in electron_subs {
                        raw.push(base.join(sub));
                    }
                }
                raw.push(r.join(r"Code\CachedExtensionVSIXs"));
                raw.push(r.join(r"Cursor\CachedExtensionVSIXs"));
                raw.push(r.join(r"Microsoft\Teams\Cache"));
                raw.push(r.join(r"Microsoft\Teams\Code Cache"));
                raw.push(r.join(r"Microsoft\Teams\GPUCache"));
                raw.push(r.join(r"Microsoft\Teams\logs"));
                raw.push(r.join(r"Microsoft\Teams\tmp"));
                raw.push(r.join(r"obs-studio\logs"));
                raw.push(r.join(r"obs-studio\crashes"));
                raw.push(r.join(r"obs-studio\plugin_config\obs-browser\Cache"));
                raw.push(r.join(r"Zoom\logs"));
            }
            if let Some(ref l) = local {
                raw.push(l.join(r"Spotify\Browser\Cache"));
                raw.push(l.join(r"Spotify\Browser\Code Cache"));
                raw.push(l.join(r"Spotify\Browser\GPUCache"));
                raw.push(l.join(r"Roblox\logs"));
                raw.push(l.join(r"Roblox\Downloads"));
                raw.push(l.join(r"CapCut\User Data\Cache"));
                raw.push(l.join(r"Microsoft\OneDrive\logs"));
                raw.push(l.join(r"Microsoft\EdgeUpdate\Log"));
                let new_teams = l.join(r"Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\Default");
                for sub in ["Cache", "Code Cache", "GPUCache"] {
                    raw.push(new_teams.join(sub));
                }
            }
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "messenger_cache" => {
            let mut raw = Vec::new();
            if let Some(ref r) = roaming {
                raw.push(r.join(r"Telegram Desktop\tdata\user_data\cache"));
                raw.push(r.join(r"Telegram Desktop\tdata\user_data\media_cache"));
            }
            if let Some(ref l) = local {
                let packages = l.join("Packages");
                if packages.is_dir()
                    && !has_reparse_ancestor(&packages)
                    && let Ok(entries) = fs::read_dir(&packages)
                {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with("TelegramMessengerLLP.TelegramDesktop_") {
                            let base = entry
                                .path()
                                .join(r"LocalCache\Roaming\Telegram Desktop UWP\tdata\user_data");
                            raw.push(base.join("cache"));
                            raw.push(base.join("media_cache"));
                        }
                    }
                }
            }
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "shader_cache" => {
            let mut raw = Vec::new();
            if let Some(ref l) = local {
                for rel in [
                    "D3DSCache",
                    r"NVIDIA\DXCache",
                    r"NVIDIA\GLCache",
                    r"NVIDIA\OptixCache",
                    r"NVIDIA Corporation\NV_Cache",
                    r"AMD\DxCache",
                    r"AMD\DxcCache",
                    r"AMD\GLCache",
                    r"AMD\VkCache",
                    r"Intel\ShaderCache",
                    r"Mesa\shader_cache",
                ] {
                    raw.push(l.join(rel));
                }
            }
            if let Some(ref ll) = low {
                for rel in [
                    r"NVIDIA\DXCache",
                    r"NVIDIA\GLCache",
                    r"NVIDIA\OptixCache",
                    r"NVIDIA\PerDriverVersion\DXCache",
                    r"AMD\DxCache",
                    r"AMD\DxcCache",
                    r"AMD\GLCache",
                    r"AMD\VkCache",
                    r"AMD\OglCache",
                    r"Intel\ShaderCache",
                ] {
                    raw.push(ll.join(rel));
                }
            }
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "game_launcher_caches" => {
            let mut raw = Vec::new();
            if let Some(ref l) = local {
                raw.push(l.join(r"Steam\htmlcache"));
                let epic_saved = l.join(r"EpicGamesLauncher\Saved");
                push_prefix_subdirs(&epic_saved, &["webcache"], &mut raw);
                raw.push(epic_saved.join("Logs"));
                raw.push(epic_saved.join("Crashes"));
                raw.push(l.join(r"Battle.net\Cache"));
                raw.push(l.join(r"Battle.net\BrowserCaches"));
                raw.push(l.join(r"Blizzard Entertainment\Logs"));
                raw.push(l.join(r"Blizzard Entertainment\Telemetry"));
                raw.push(l.join(r"Riot Games\Riot Client\Logs"));
                raw.push(l.join(r"Riot Games\Riot Client\Data\Cache"));
                raw.push(l.join(r"Electronic Arts\EA Desktop\cache"));
                raw.push(l.join(r"Electronic Arts\EA Desktop\Logs"));
                raw.push(l.join(r"Ubisoft Game Launcher\cache"));
                raw.push(l.join(r"Ubisoft Game Launcher\logs"));
                raw.push(l.join(r"Overwolf\Log"));
            }
            if let Some(ref r) = roaming {
                raw.push(r.join(r"Battle.net\Logs"));
            }
            if let Some(ref p) = pd {
                raw.push(p.join(r"GOG.com\Galaxy\webcache"));
                raw.push(p.join(r"GOG.com\Galaxy\logs"));
            }
            for steam in steam_installs_on_drive(drive) {
                raw.push(steam.join(r"appcache\httpcache"));
                raw.push(steam.join("logs"));
                raw.push(steam.join("dumps"));
            }
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "game_shader_downloads" => {
            let mut shaders = Vec::new();
            let mut steam_temp = Vec::new();
            let mut steam_dl = Vec::new();
            for lib in steam_libraries_on_drive(drive) {
                shaders.push(lib.join(r"steamapps\shadercache"));
                steam_temp.push(lib.join(r"steamapps\temp"));
                steam_dl.push(lib.join(r"steamapps\downloading"));
            }
            push_env_path(&mut shaders, "UE-LocalDataCachePath", &[]);
            if let Some(ref l) = local {
                shaders.push(l.join(r"UnrealEngine\Common\DerivedDataCache"));
                shaders.push(l.join(r"Unity\cache\GiCache"));
                shaders.push(l.join(r"Unity\cache\npm"));
                shaders.push(l.join(r"Unity\cache\packages"));
            }
            if let Some(ref ll) = low {
                shaders.push(ll.join(r"Unity\Caches"));
            }
            push_safe_paths(shaders, drive, &mut specs, None);
            push_safe_paths(steam_temp, drive, &mut specs, Some(Duration::from_secs(24 * 3600)));
            push_safe_paths(steam_dl, drive, &mut specs, Some(Duration::from_secs(7 * 24 * 3600)));
        }
        "dev_pkg_caches" => {
            let mut raw = Vec::new();
            push_env_path(&mut raw, "NPM_CONFIG_CACHE", &[]);
            push_env_path(&mut raw, "npm_config_cache", &[]);
            push_env_path(&mut raw, "YARN_CACHE_FOLDER", &[]);
            push_env_path(&mut raw, "BUN_INSTALL_CACHE_DIR", &[]);
            push_env_path(&mut raw, "PIP_CACHE_DIR", &[]);
            push_env_path(&mut raw, "UV_CACHE_DIR", &[]);
            push_env_path(&mut raw, "POETRY_CACHE_DIR", &[]);
            push_env_path(&mut raw, "CARGO_HOME", &[r"registry\cache"]);
            push_env_path(&mut raw, "CARGO_HOME", &[r"registry\src"]);
            push_env_path(&mut raw, "RUSTUP_HOME", &["downloads"]);
            push_env_path(&mut raw, "RUSTUP_HOME", &["tmp"]);
            push_env_path(&mut raw, "GOCACHE", &[]);
            push_env_path(&mut raw, "GOMODCACHE", &["cache"]);
            push_env_path(&mut raw, "GRADLE_USER_HOME", &["caches"]);
            push_env_path(&mut raw, "GRADLE_USER_HOME", &["daemon"]);
            push_env_path(&mut raw, "VCPKG_DEFAULT_BINARY_CACHE", &[]);

            if let Some(ref l) = local {
                for rel in [
                    "npm-cache",
                    "pnpm-cache",
                    r"pnpm\metadata-cache",
                    r"Yarn\Cache",
                    r"electron\Cache",
                    r"node-gyp\Cache",
                    r"Cypress\Cache",
                    r"pip\cache",
                    r"uv\cache",
                    r"pypoetry\Cache",
                    "go-build",
                    r"NuGet\v3-cache",
                    r"NuGet\plugins-cache",
                    r"NuGet\http-cache",
                    r"vcpkg\archives",
                ] {
                    raw.push(l.join(rel));
                }
            }
            if let Some(ref r) = roaming {
                raw.push(r.join("npm-cache"));
            }
            if let Some(ref h) = home {
                for rel in [
                    r".bun\install\cache",
                    r".cache\pip",
                    r".cache\uv",
                    r".cargo\registry\cache",
                    r".cargo\registry\src",
                    r".rustup\downloads",
                    r".rustup\tmp",
                    r"go\pkg\mod\cache",
                    r".gradle\caches",
                    r".gradle\daemon",
                    r".android\cache",
                    r".android\build-cache",
                ] {
                    raw.push(h.join(rel));
                }
            }
            raw.push(target.root.join("npm-cache"));
            raw.push(target.root.join("pip-cache"));
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "ide_creative_caches" => {
            let mut raw = Vec::new();
            if let Some(ref l) = local {
                push_subdirs_matching(&l.join("JetBrains"), &["caches", "index", "log", "tmp"], &mut raw);
                let mut studio_dirs = Vec::new();
                push_prefix_subdirs(&l.join("Google"), &["androidstudio"], &mut studio_dirs);
                for dir in studio_dirs {
                    for sub in ["caches", "index", "log", "tmp"] {
                        raw.push(dir.join(sub));
                    }
                }
                push_subdirs_matching(&l.join(r"Microsoft\VisualStudio"), &["ComponentModelCache"], &mut raw);
                raw.push(l.join(r"Blender Foundation\Blender\Cache"));
            }
            if let Some(ref r) = roaming {
                raw.push(r.join(r"Adobe\Common\Media Cache"));
                raw.push(r.join(r"Adobe\Common\Media Cache Files"));
                raw.push(r.join(r"Adobe\Common\Peak Files"));
                raw.push(r.join(r"Adobe\Common\Team Projects Cache"));
            }
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "windows_temp" => {
            let p = win.join("Temp");
            if is_on_drive(&p, drive) {
                specs.push(RootSpec::recursive(p, temp_age));
            }
        }
        "delivery_opt" => {
            let mut raw = vec![win.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache")];
            raw.push(win.join(r"SoftwareDistribution\DeliveryOptimization\Cache"));
            if let Some(ref p) = pd {
                raw.push(p.join(r"Microsoft\Windows\DeliveryOptimization\Cache"));
            }
            for p in dedup_on_drive(raw, drive) {
                specs.push(RootSpec::recursive(p, None));
            }
        }
        "system_dumps" => {
            for rel in ["Minidump", "LiveKernelReports"] {
                let p = win.join(rel);
                if is_on_drive(&p, drive) {
                    specs.push(RootSpec::recursive(p, None));
                }
            }
            if is_on_drive(&win, drive) {
                specs.push(RootSpec {
                    path: win.clone(),
                    filter: NameFilter::ExactNames(&["memory.dmp"]),
                    min_age: None,
                    max_depth: Some(1),
                    remove_empty_dirs: false,
                    protect_descendants: false,
                });
            }
        }
        "system_logs" => {
            if is_on_drive(&win, drive) {
                specs.push(RootSpec {
                    path: win.join(r"Logs\CBS"),
                    filter: NameFilter::Extensions(&["log", "cab"]),
                    min_age: Some(Duration::from_secs(24 * 3600)),
                    max_depth: None,
                    remove_empty_dirs: false,
                    protect_descendants: false,
                });
                for rel in [r"Logs\DISM", r"Logs\MoSetup", r"Logs\WindowsUpdate"] {
                    specs.push(RootSpec {
                        path: win.join(rel),
                        filter: NameFilter::Extensions(&["log", "bak", "etl"]),
                        min_age: None,
                        max_depth: None,
                        remove_empty_dirs: false,
                        protect_descendants: false,
                    });
                }
                specs.push(RootSpec {
                    path: win.join("Panther"),
                    filter: NameFilter::Extensions(&["log", "etl"]),
                    min_age: None,
                    max_depth: None,
                    remove_empty_dirs: false,
                    protect_descendants: false,
                });
                specs.push(RootSpec {
                    path: win.join("INF"),
                    filter: NameFilter::PrefixAndExt {
                        prefix: "setupapi.",
                        ext: "log",
                    },
                    min_age: None,
                    max_depth: Some(1),
                    remove_empty_dirs: false,
                    protect_descendants: false,
                });
            }
            if let Some(ref p) = pd {
                for rel in [
                    r"Microsoft\Windows\WER\ReportArchive",
                    r"Microsoft\Windows\WER\ReportQueue",
                    r"Microsoft\Windows\WER\Temp",
                    r"Microsoft\Windows Defender\Scans\History\Results\Resource",
                    r"Microsoft\Windows Defender\Scans\History\Results\Quick",
                    r"Microsoft\Windows Defender\Scans\History\Service",
                ] {
                    let path = p.join(rel);
                    if is_on_drive(&path, drive) {
                        specs.push(RootSpec {
                            path,
                            filter: NameFilter::Any,
                            min_age: None,
                            max_depth: None,
                            remove_empty_dirs: false,
                            protect_descendants: false,
                        });
                    }
                }
                let def_support = p.join(r"Microsoft\Windows Defender\Support");
                if is_on_drive(&def_support, drive) {
                    specs.push(RootSpec {
                        path: def_support,
                        filter: NameFilter::Extensions(&["log", "cab"]),
                        min_age: None,
                        max_depth: None,
                        remove_empty_dirs: false,
                        protect_descendants: false,
                    });
                }
            }
        }
        "windows_update" => {
            let p = win.join(r"SoftwareDistribution\Download");
            if is_on_drive(&p, drive) {
                specs.push(RootSpec::recursive(p, None));
            }
        }
        "driver_installers" => {
            let mut raw = Vec::new();
            if let Some(ref p) = pd {
                raw.push(p.join(r"NVIDIA Corporation\NV_Cache"));
                raw.push(p.join(r"NVIDIA Corporation\Downloader"));
            }
            raw.push(target.root.join(r"NVIDIA\DisplayDriver"));
            raw.push(target.root.join(r"AMD\AMD-Software-Installer"));
            raw.push(target.root.join(r"AMD\Chipset_Software"));
            let amd_root = target.root.join("AMD");
            push_prefix_subdirs(&amd_root, &["radeon-software-", "win10-", "win11-"], &mut raw);
            raw.push(target.root.join(r"Intel\Logs"));
            push_safe_paths(raw, drive, &mut specs, None);
        }
        "font_cache" => {
            let p = win.join(r"ServiceProfiles\LocalService\AppData\Local\FontCache");
            if is_on_drive(&p, drive) {
                specs.push(RootSpec {
                    path: p,
                    filter: NameFilter::Extensions(&["dat"]),
                    min_age: None,
                    max_depth: Some(1),
                    remove_empty_dirs: false,
                    protect_descendants: false,
                });
            }
        }
        "prefetch" => {
            let p = win.join("Prefetch");
            if is_on_drive(&p, drive) {
                specs.push(RootSpec {
                    path: p,
                    filter: NameFilter::Extensions(&["pf"]),
                    min_age: None,
                    max_depth: Some(1),
                    remove_empty_dirs: false,
                    protect_descendants: false,
                });
            }
        }
        "custom_paths" => {
            let mut seen = HashSet::new();
            for entry in &opts.custom_paths {
                if let Ok(valid) = validate_custom_path(entry, Some(drive))
                    && seen.insert(super::paths::normalize(&valid))
                {
                    let mut spec = RootSpec::recursive(valid, None);
                    spec.protect_descendants = true;
                    specs.push(spec);
                }
            }
        }
        _ => {}
    }

    specs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_filter_secondary_drive_categories() {
        let opts = CleanOptions::default();
        assert!(!opts.include_dev_caches);
        assert!(!opts.include_recycle_bin);
        let defs = definitions();
        let dev = defs.iter().find(|d| d.id == "dev_pkg_caches").unwrap();
        assert!(!category_enabled_by_options(dev, &opts));

        let d_target = DriveTarget {
            drive: "D:".into(),
            root: PathBuf::from(r"D:\"),
            root_str: r"D:\".into(),
            is_system: false,
        };
        let win_update = defs.iter().find(|d| d.id == "windows_update").unwrap();
        assert_eq!(win_update.scope, CategoryScope::SystemDriveOnly);
        let specs = resolve_roots("user_temp", &d_target, &opts);
        assert!(specs.iter().all(|s| is_on_drive(&s.path, "D:")));
    }
}
