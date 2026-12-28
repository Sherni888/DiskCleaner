use super::paths::{
    has_blocked_attrs, is_excluded_normalized, is_protected_path, is_strict_child, normalize,
};
use serde::Serialize;
use std::fs;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[derive(Debug, Clone, Copy, Default)]
pub enum NameFilter {
    #[default]
    Any,
    ThumbCache,
    Extensions(&'static [&'static str]),
    ExactNames(&'static [&'static str]),
    PrefixAndExt {
        prefix: &'static str,
        ext: &'static str,
    },
}

#[derive(Debug, Clone)]
pub struct RootSpec {
    pub path: PathBuf,
    pub filter: NameFilter,
    pub min_age: Option<Duration>,
    pub max_depth: Option<usize>,
    pub remove_empty_dirs: bool,
    pub protect_descendants: bool,
}

impl RootSpec {
    pub fn recursive(path: PathBuf, min_age: Option<Duration>) -> Self {
        Self {
            path,
            filter: NameFilter::Any,
            min_age,
            max_depth: None,
            remove_empty_dirs: true,
            protect_descendants: false,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpStats {
    pub bytes: u64,
    pub files: u64,
    pub skipped_locked: u64,
    pub skipped_denied: u64,
    pub skipped_recent: u64,
    pub skipped_reparse: u64,
    pub skipped_excluded: u64,
    pub skipped_other: u64,
}

impl OpStats {
    pub fn add(&mut self, other: &OpStats) {
        self.bytes += other.bytes;
        self.files += other.files;
        self.skipped_locked += other.skipped_locked;
        self.skipped_denied += other.skipped_denied;
        self.skipped_recent += other.skipped_recent;
        self.skipped_reparse += other.skipped_reparse;
        self.skipped_excluded += other.skipped_excluded;
        self.skipped_other += other.skipped_other;
    }
}

pub fn scan_root_spec(spec: &RootSpec, excluded: &[PathBuf]) -> OpStats {
    let norm_excluded: Vec<PathBuf> = excluded.iter().map(|p| normalize(p)).collect();
    let mut stats = OpStats::default();
    walk(&spec.path, &spec.path, spec, 0, false, &norm_excluded, &mut stats);
    stats
}

pub fn clean_root_spec(spec: &RootSpec, excluded: &[PathBuf]) -> OpStats {
    let norm_excluded: Vec<PathBuf> = excluded.iter().map(|p| normalize(p)).collect();
    let mut stats = OpStats::default();
    walk(&spec.path, &spec.path, spec, 0, true, &norm_excluded, &mut stats);
    stats
}

pub(crate) fn measure_dir(path: &Path, excluded: &[PathBuf]) -> (u64, u64) {
    let norm_excluded: Vec<PathBuf> = excluded.iter().map(|p| normalize(p)).collect();
    measure_dir_inner(path, &norm_excluded)
}

pub(crate) fn measure_dir_normalized(path: &Path, norm_excluded: &[PathBuf]) -> (u64, u64) {
    measure_dir_inner(path, norm_excluded)
}

fn measure_dir_inner(path: &Path, norm_excluded: &[PathBuf]) -> (u64, u64) {
    if is_excluded_normalized(path, norm_excluded) {
        return (0, 0);
    }
    let Ok(root_meta) = fs::symlink_metadata(path) else {
        return (0, 0);
    };
    if has_blocked_attrs(root_meta.file_attributes()) || !root_meta.is_dir() {
        return (0, 0);
    }
    let mut bytes = 0u64;
    let mut files = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let child = entry.path();
        if is_excluded_normalized(&child, norm_excluded) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&child) else {
            continue;
        };
        if has_blocked_attrs(meta.file_attributes()) {
            continue;
        }
        if meta.is_dir() {
            let (sub_bytes, sub_files) = measure_dir_inner(&child, norm_excluded);
            bytes = bytes.saturating_add(sub_bytes);
            files = files.saturating_add(sub_files);
        } else if meta.is_file() {
            bytes = bytes.saturating_add(meta.len());
            files = files.saturating_add(1);
        }
    }
    (bytes, files)
}

fn walk(
    root: &Path,
    current: &Path,
    spec: &RootSpec,
    depth: usize,
    delete: bool,
    excluded: &[PathBuf],
    stats: &mut OpStats,
) {
    let entries = match fs::read_dir(current) {
        Ok(entries) => entries,
        Err(err) => {
            count_error(stats, &err);
            return;
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                count_error(stats, &err);
                continue;
            }
        };
        let path = entry.path();

        if is_excluded_normalized(&path, excluded) {
            stats.skipped_excluded += 1;
            continue;
        }
        if !is_strict_child(&path, root) {
            stats.skipped_other += 1;
            continue;
        }

        let meta = match fs::symlink_metadata(&path) {
            Ok(meta) => meta,
            Err(err) => {
                count_error(stats, &err);
                continue;
            }
        };
        if has_blocked_attrs(meta.file_attributes()) {
            stats.skipped_reparse += 1;
            continue;
        }

        if meta.is_dir() {
            if spec.protect_descendants && is_protected_path(&path) {
                stats.skipped_other += 1;
                continue;
            }
            let can_recurse = spec.max_depth.is_none_or(|max| depth + 1 < max);
            if can_recurse {
                let mut nested = OpStats::default();
                walk(root, &path, spec, depth + 1, delete, excluded, &mut nested);
                stats.add(&nested);
                if delete
                    && spec.remove_empty_dirs
                    && matches!(spec.filter, NameFilter::Any)
                    && spec.min_age.is_none()
                {
                    let _ = fs::remove_dir(&path);
                }
            }
            continue;
        }

        if !meta.is_file() {
            continue;
        }
        if !matches_filter(&path, spec.filter) {
            continue;
        }
        if is_too_recent(&meta, spec.min_age) {
            stats.skipped_recent += 1;
            continue;
        }

        if delete {
            match delete_checked(&path, root, excluded) {
                Ok(()) => {
                    stats.files += 1;
                    stats.bytes += meta.len();
                }
                Err(err) => count_error(stats, &err),
            }
        } else {
            stats.files += 1;
            stats.bytes += meta.len();
        }
    }
}

fn delete_checked(path: &Path, root: &Path, norm_excluded: &[PathBuf]) -> io::Result<()> {
    if is_excluded_normalized(path, norm_excluded) || !is_strict_child(path, root) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "path rejected",
        ));
    }
    delete_file(path)
}

fn matches_filter(path: &Path, filter: NameFilter) -> bool {
    let Some(name_str) = path.file_name().and_then(|n| n.to_str()) else {
        return matches!(filter, NameFilter::Any);
    };
    let lower = name_str.to_ascii_lowercase();
    match filter {
        NameFilter::Any => true,
        NameFilter::ThumbCache => {
            (lower.starts_with("thumbcache_") || lower.starts_with("iconcache_"))
                && lower.ends_with(".db")
        }
        NameFilter::Extensions(exts) => {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            ext.is_some_and(|e| exts.iter().any(|allowed| *allowed == e))
        }
        NameFilter::ExactNames(names) => names.iter().any(|allowed| *allowed == lower),
        NameFilter::PrefixAndExt { prefix, ext } => {
            if !lower.starts_with(prefix) {
                return false;
            }
            lower
                .strip_suffix(ext)
                .is_some_and(|stem| stem.ends_with('.'))
        }
    }
}

fn is_too_recent(meta: &fs::Metadata, min_age: Option<Duration>) -> bool {
    let Some(min_age) = min_age else {
        return false;
    };
    let Ok(modified) = meta.modified() else {
        return false;
    };
    SystemTime::now()
        .duration_since(modified)
        .map(|age| age < min_age)
        .unwrap_or(true) // Fail-safe: treat future timestamps as recent
}

fn delete_file(path: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(path)?;
    if has_blocked_attrs(meta.file_attributes()) {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "reparse or cloud path rejected",
        ));
    }
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            let mut perms = meta.permissions();
            if perms.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perms.set_readonly(false);
                fs::set_permissions(path, perms)?;
                fs::remove_file(path)
            } else {
                Err(err)
            }
        }
        Err(err) => Err(err),
    }
}

fn count_error(stats: &mut OpStats, err: &io::Error) {
    match err.raw_os_error() {
        Some(5) => stats.skipped_denied += 1,
        Some(32) | Some(33) => stats.skipped_locked += 1,
        _ if err.kind() == io::ErrorKind::PermissionDenied => stats.skipped_denied += 1,
        _ => stats.skipped_other += 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn cleans_only_inside_fixture_root_and_respects_filter_and_depth() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("diskcleaner-fixture-{stamp}"));
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("a.log"), b"12345").unwrap();
        fs::write(root.join("keep.txt"), b"999").unwrap();
        fs::write(root.join("nested").join("deep.log"), b"123").unwrap();

        let top_only = RootSpec {
            path: root.clone(),
            filter: NameFilter::Extensions(&["log"]),
            min_age: None,
            max_depth: Some(1),
            remove_empty_dirs: false,
            protect_descendants: false,
        };
        let scanned = scan_root_spec(&top_only, &[]);
        assert_eq!(scanned.files, 1);
        assert_eq!(scanned.bytes, 5);

        let cleaned = clean_root_spec(&top_only, &[]);
        assert_eq!(cleaned.files, 1);
        assert!(root.join("keep.txt").exists());
        assert!(root.join("nested").join("deep.log").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn scan_and_clean_respect_exclusions() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("diskcleaner-excl-{stamp}"));
        fs::create_dir_all(root.join("keep")).unwrap();
        fs::create_dir_all(root.join("keep2")).unwrap();
        fs::write(root.join("keep").join("safe.bin"), b"1234").unwrap();
        fs::write(root.join("keep2").join("del.bin"), b"12345").unwrap();
        fs::write(root.join("skip.tmp"), b"99").unwrap();
        fs::write(root.join("drop.tmp"), b"123456").unwrap();

        let excluded = vec![root.join("keep"), root.join("skip.tmp")];
        let spec = RootSpec::recursive(root.clone(), None);
        let scanned = scan_root_spec(&spec, &excluded);
        assert_eq!(scanned.files, 2);
        assert_eq!(scanned.bytes, 11);
        assert!(scanned.skipped_excluded >= 2);

        let cleaned = clean_root_spec(&spec, &excluded);
        assert_eq!(cleaned.files, 2);
        assert!(root.join("keep").join("safe.bin").exists());
        assert!(root.join("skip.tmp").exists());
        assert!(!root.join("keep2").join("del.bin").exists());
        assert!(!root.join("drop.tmp").exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn min_age_skips_recent_and_readonly_file_deleted() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("diskcleaner-age-ro-{stamp}"));
        fs::create_dir_all(&root).unwrap();
        let ro = root.join("readonly.tmp");
        fs::write(&ro, b"123").unwrap();
        let mut perms = fs::symlink_metadata(&ro).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&ro, perms).unwrap();

        let aged = RootSpec::recursive(root.clone(), Some(Duration::from_secs(3600)));
        let scan_recent = scan_root_spec(&aged, &[]);
        assert_eq!(scan_recent.files, 0);
        assert_eq!(scan_recent.skipped_recent, 1);

        let immediate = RootSpec::recursive(root.clone(), None);
        let cleaned = clean_root_spec(&immediate, &[]);
        assert_eq!(cleaned.files, 1);
        assert!(!ro.exists());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn name_filters_thumbcache_exact_and_prefix_ext() {
        assert!(matches_filter(Path::new(r"C:\a\thumbcache_256.db"), NameFilter::ThumbCache));
        assert!(matches_filter(Path::new(r"C:\a\IconCache_16.db"), NameFilter::ThumbCache));
        assert!(!matches_filter(Path::new(r"C:\a\other.db"), NameFilter::ThumbCache));

        let exact = NameFilter::ExactNames(&["memory.dmp"]);
        assert!(matches_filter(Path::new(r"C:\Windows\MEMORY.DMP"), exact));
        assert!(!matches_filter(Path::new(r"C:\Windows\memory2.dmp"), exact));

        let setup = NameFilter::PrefixAndExt {
            prefix: "setupapi.",
            ext: "log",
        };
        assert!(matches_filter(Path::new(r"C:\Windows\INF\setupapi.dev.log"), setup));
        assert!(!matches_filter(Path::new(r"C:\Windows\INF\setupapi.dev.txt"), setup));
    }
}
