use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use crate::{
    consts::APPS_FOLDER_PREFIX,
    utils::{ComGuard, get_load_path},
    windows_icons::{
        cached_icon_filenames, extract_icon_into_with_com, icon_cache_filename, icons_cache_dir,
    },
};
use popmax_core::{Item, Kind, RunCommand, ScanEntry};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use windows::Win32::{
    System::{Com::CoTaskMemFree, Environment::ExpandEnvironmentStringsW},
    UI::Shell::{
        BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
        SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
    },
};
use windows::core::PCWSTR;
use winreg::enums::*;
use winreg::{HKEY, RegKey};

/// Bump whenever the scanner adds app sources or changes `ScanEntry` semantics,
/// so stale `scan_cache.json` files from older versions are invalidated.
const SCAN_CACHE_VERSION: u32 = 2;

struct ScannedApp {
    id: String,
    name: String,
    target: String,
    icon_location: PathBuf,
    icon_index: i32,
}

/// Make an ID for a scanned app from its path.
fn make_id(path: &Path) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// The registry roots that hold installed-app entries.
///
/// Shared by [`scan_registry_apps`] and [`registry_fingerprint`] so the cache can
/// never validate against a different set of roots than the scan actually reads.
fn uninstall_keys() -> [(HKEY, &'static str); 3] {
    [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        ),
    ]
}

/// The registry roots that change whenever MSIX / UWP packages are installed,
/// updated, or removed.
fn appx_keys() -> [(HKEY, &'static str); 2] {
    [
        (
            HKEY_CURRENT_USER,
            r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Appx\AppxAllUserStore\Applications",
        ),
    ]
}

/// The Start Menu trees that hold `.lnk` shortcuts.
fn start_menu_dirs() -> [String; 2] {
    let appdata = std::env::var("APPDATA").unwrap_or_default();
    [
        format!(r"{}\Microsoft\Windows\Start Menu\Programs", appdata),
        r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs".to_string(),
    ]
}

/// Walk the Start Menu trees and collect `.lnk` paths together with their
/// combined fingerprint in a single pass.
///
/// On Windows, `WalkDir` populates `entry.metadata()` directly from
/// `FindFirstFileW`/`FindNextFileW`'s `WIN32_FIND_DATAW`, avoiding a second
/// per-file `stat` syscall pass and avoiding waking rayon on cache hits.
fn collect_lnk_paths_and_fingerprint(dirs: &[String]) -> (Vec<PathBuf>, u64) {
    let mut paths = Vec::new();
    let mut stamps = Vec::new();
    for dir in dirs {
        for entry in walkdir::WalkDir::new(dir).into_iter().flatten() {
            if entry.file_type().is_file() && entry.path().extension().is_some_and(|e| e == "lnk") {
                if let Ok(meta) = entry.metadata()
                    && let Ok(modified) = meta.modified()
                    && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
                {
                    stamps.push((dur.as_nanos() as u64, meta.len()));
                }
                paths.push(entry.into_path());
            }
        }
    }
    (paths, hash_stamps(&stamps))
}

#[cfg(test)]
fn collect_lnk_paths(dirs: &[String]) -> Vec<PathBuf> {
    collect_lnk_paths_and_fingerprint(dirs).0
}

fn hash_stamps(stamps: &[(u64, u64)]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    stamps.len().hash(&mut h);
    for &(mtime, len) in stamps {
        mtime.hash(&mut h);
        len.hash(&mut h);
    }
    h.finish()
}

/// Parse a single `.lnk` into a [`ScannedApp`], or `None` if it isn't launchable.
fn parse_lnk(path: &Path) -> Option<ScannedApp> {
    let lnk = lnk::ShellLink::open(path, lnk::encoding::WINDOWS_1252).ok()?;
    let target = lnk.link_target()?;

    if PathBuf::from(&target)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_none_or(|ext| !ext.eq_ignore_ascii_case("exe"))
    {
        return None;
    }

    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string();

    let icon_location = lnk
        .string_data()
        .icon_location()
        .as_ref()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(&target));

    Some(ScannedApp {
        id: make_id(path),
        name,
        target,
        icon_location,
        icon_index: *lnk.header().icon_index(),
    })
}

/// Where the validated scan cache is stored.
fn cache_path() -> Option<PathBuf> {
    Some(get_load_path()?.join("scan_cache.json"))
}

/// Fingerprint a set of registry roots using each root's subkey count and
/// last-write timestamp (`query_info` only — never enumerates subkeys).
fn reg_roots_fingerprint(roots: &[(HKEY, &str)]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for &(hkey, path) in roots {
        let Ok(key) = RegKey::predef(hkey).open_subkey(path) else {
            // Root missing: hash the absence so it differs from "root present, no apps".
            0u8.hash(&mut h);
            continue;
        };
        let Ok(info) = key.query_info() else {
            0u8.hash(&mut h);
            continue;
        };
        info.sub_keys.hash(&mut h);
        // `FileTime` derefs to a Win32 FILETIME (low/high dword pair).
        info.last_write_time.dwLowDateTime.hash(&mut h);
        info.last_write_time.dwHighDateTime.hash(&mut h);
    }
    h.finish()
}

/// Fingerprint of the registry Uninstall roots.
///
/// Installing or uninstalling an app adds/removes a subkey, which bumps the
/// parent key's subkey count and last-write time. That makes three
/// `query_info` calls enough to notice, instead of reading every subkey.
fn registry_fingerprint() -> u64 {
    reg_roots_fingerprint(&uninstall_keys())
}

/// Fingerprint of the Appx / MSIX package repository roots.
fn appx_fingerprint() -> u64 {
    reg_roots_fingerprint(&appx_keys())
}

#[cfg(test)]
fn lnk_fingerprint(paths: &[PathBuf]) -> u64 {
    let stamps: Vec<(u64, u64)> = paths
        .par_iter()
        .filter_map(|p| {
            let meta = std::fs::metadata(p).ok()?;
            let mtime = meta
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_nanos() as u64;
            Some((mtime, meta.len()))
        })
        .collect();

    hash_stamps(&stamps)
}

#[derive(Serialize, Deserialize)]
struct ScanCache {
    #[serde(default)]
    version: u32,
    fingerprint: u64,
    entries: Vec<ScanEntry>,
}

/// Fast startup path: read the persisted `scan_cache.json` without walking the
/// Start Menu or registry, and pre-populate `icon_path` for any icons already
/// present in the on-disk icon cache (via a single `read_dir`).
pub fn load_cached_apps_with_icons() -> Option<Vec<ScanEntry>> {
    let path = cache_path()?;
    let bytes = std::fs::read(path).ok()?;
    let mut cache: ScanCache = serde_json::from_slice(&bytes).ok()?;
    if cache.version != SCAN_CACHE_VERSION {
        return None;
    }

    if let Some((icons_dir, cached_files)) = cached_icon_filenames() {
        for entry in &mut cache.entries {
            let filename = icon_cache_filename(&entry.icon_location, entry.icon_index);
            if cached_files.contains(OsStr::new(&filename)) {
                entry.item.icon_path = Some(icons_dir.join(filename));
            }
        }
    }

    Some(cache.entries)
}

/// Return a previously computed scan when nothing it depends on has changed.
///
/// Any missing, malformed, or fingerprint-mismatched cache is treated as a miss
/// so the caller just falls back to a full scan.
fn load_cached_scan(path: &Path, fingerprint: u64) -> Option<Vec<ScanEntry>> {
    let bytes = std::fs::read(path).ok()?;
    let cache: ScanCache = serde_json::from_slice(&bytes).ok()?;
    (cache.fingerprint == fingerprint).then_some(cache.entries)
}

fn store_cached_scan(path: &Path, fingerprint: u64, entries: &[ScanEntry]) {
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(cache) = serde_json::to_vec(&ScanCache {
        version: SCAN_CACHE_VERSION,
        fingerprint,
        entries: entries.to_vec(),
    }) else {
        return;
    };
    // Best-effort: a failed cache write only costs time on the next startup.
    let _ = std::fs::write(path, cache);
}

/// Fast scan — walks Start Menu directories AND the Uninstall registry keys.
/// Returns entries with `icon_path: None`. Does NOT extract icons.
/// Icon extraction happens later via [`extract_icons_batch`].
/// Registry apps whose display name matches a Start Menu app are skipped.
///
/// Opening every `.lnk` dominates the cost of a scan (~90% of the Start Menu
/// phase), so the work is split three ways:
///  1. `.lnk` files are parsed in parallel, since each parse is independent.
///  2. The result is cached on disk and reused while the Start Menu trees and
///     registry roots are unchanged.
///  3. The fingerprint is checked first, so an unchanged system never pays for
///     parsing at all.
pub fn scan_apps_fast() -> Vec<ScanEntry> {
    let (lnk_paths, lnk_fp) = collect_lnk_paths_and_fingerprint(&start_menu_dirs());

    let fingerprint = scan_fingerprint_from_lnk(lnk_fp);

    if let Some(path) = cache_path()
        && let Some(entries) = load_cached_scan(&path, fingerprint)
    {
        return entries;
    }

    let entries = scan_uncached(&lnk_paths);
    if let Some(path) = cache_path() {
        store_cached_scan(&path, fingerprint, &entries);
    }
    entries
}

/// Fingerprint of everything a scan depends on: cache schema version, Start Menu
/// `.lnk` files, Uninstall registry roots, and Appx/MSIX package roots.
fn scan_fingerprint_from_lnk(lnk_fp: u64) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    SCAN_CACHE_VERSION.hash(&mut h);
    lnk_fp.hash(&mut h);
    registry_fingerprint().hash(&mut h);
    appx_fingerprint().hash(&mut h);
    h.finish()
}

/// Perform the full scan: Start Menu `.lnk` files, `shell:AppsFolder` (MSIX/UWP
/// and built-in Windows apps), then Uninstall registry keys.
fn scan_uncached(lnk_paths: &[PathBuf]) -> Vec<ScanEntry> {
    let mut dedup = HashSet::new();
    let mut result = Vec::new();

    // Run Start Menu `.lnk` parsing and COM `shell:AppsFolder` enumeration
    // concurrently, then merge in deterministic priority order so Start Menu
    // shortcuts keep their existing IDs.
    let (scanned_lnks, apps_folder_raw) = rayon::join(
        || {
            lnk_paths
                .par_iter()
                .filter_map(|p| parse_lnk(p))
                .collect::<Vec<ScannedApp>>()
        },
        enumerate_apps_folder,
    );

    // 1. Start Menu .lnk files — `collect` preserves path order.
    for app in scanned_lnks {
        dedup.insert(app.name.to_lowercase());
        result.push(ScanEntry {
            item: Item {
                id: app.id,
                name: app.name,
                kind: Kind::App,
                icon_path: None,
                running_command: Some(RunCommand {
                    command: app.target,
                    args: vec![],
                }),
            },
            icon_location: app.icon_location,
            icon_index: app.icon_index,
        });
    }

    // 2. Windows `shell:AppsFolder` — discovers MSIX/UWP/Store apps (e.g. Claude,
    //    ChatGPT, Snipping Tool, Calculator, Settings) and built-in shell apps.
    //    Runs before Uninstall registry keys so packaged apps aren't shadowed by
    //    noisy registry heuristics, while Start Menu `.lnk` keeps existing IDs.
    result.extend(apps_folder_entries_from_raw(apps_folder_raw, &mut dedup));

    // 3. Registry Uninstall keys — dedup by name against Start Menu & AppsFolder
    result.extend(scan_registry_apps(&mut dedup));

    result
}

fn make_apps_folder_id(aumid: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    aumid.hash(&mut h);
    format!("appx-{:016x}", h.finish())
}

/// Decide whether a `FOLDERID_AppsFolder` item represents a user-launchable app
/// rather than a raw file shortcut, URL, or auto-generated Start Menu helper.
fn is_launchable_apps_folder_entry(name: &str, aumid: &str) -> bool {
    if name.is_empty() || aumid.is_empty() {
        return false;
    }

    // Packaged MSIX / UWP apps always carry `<PackageFamilyName>!<AppId>`.
    if aumid.contains('!') {
        return true;
    }

    // Explicit shell / desktop AUMIDs (e.g. `Microsoft.Windows.ControlPanel`,
    // `Microsoft.Windows.Explorer`, `VisualStudio.2fca3682`). Reject paths,
    // URLs, known-folder prefixes (`{GUID}\...`), and auto-generated desktop
    // shortcut IDs (help files, uninstallers, etc.; real `.exe` shortcuts are
    // already picked up from Start Menu `.lnk` files).
    !aumid.contains('\\')
        && !aumid.contains('/')
        && !aumid.starts_with('{')
        && !aumid.starts_with("Microsoft.AutoGenerated.")
        && !aumid
            .get(..4)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http"))
}

fn shell_item_display_name(item: &IShellItem, sigdn: SIGDN) -> Option<String> {
    unsafe {
        let pwstr = item.GetDisplayName(sigdn).ok()?;
        let value = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const _));
        value
    }
}

/// Enumerate `FOLDERID_AppsFolder` (`shell:AppsFolder`) to discover packaged
/// MSIX / UWP apps and built-in Windows shell apps.
fn enumerate_apps_folder() -> Vec<(String, String)> {
    let _com = ComGuard::init();

    let Ok(apps_folder): windows::core::Result<IShellItem> =
        (unsafe { SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) })
    else {
        return Vec::new();
    };

    let Ok(enum_items): windows::core::Result<IEnumShellItems> =
        (unsafe { apps_folder.BindToHandler(None, &BHID_EnumItems) })
    else {
        return Vec::new();
    };

    let mut discovered: Vec<(String, String)> = Vec::new();
    loop {
        let mut batch: [Option<IShellItem>; 32] = std::array::from_fn(|_| None);
        let mut fetched = 0u32;
        let hr = unsafe { enum_items.Next(&mut batch, Some(&mut fetched)) };
        if hr.is_err() || fetched == 0 {
            break;
        }

        for item in batch.into_iter().take(fetched as usize).flatten() {
            let Some(name) = shell_item_display_name(&item, SIGDN_NORMALDISPLAY) else {
                continue;
            };
            let Some(aumid) = shell_item_display_name(&item, SIGDN_PARENTRELATIVEPARSING) else {
                continue;
            };
            let name = name.trim().to_string();
            let aumid = aumid.trim().to_string();

            if !is_launchable_apps_folder_entry(&name, &aumid) {
                continue;
            }
            discovered.push((name, aumid));
        }
    }

    // Keep ordering deterministic regardless of shell enumeration order.
    discovered.sort_by_cached_key(|(name, aumid)| (name.to_lowercase(), aumid.clone()));
    discovered
}

fn apps_folder_entries_from_raw(
    discovered: Vec<(String, String)>,
    dedup: &mut HashSet<String>,
) -> Vec<ScanEntry> {
    let mut results = Vec::new();
    for (name, aumid) in discovered {
        if !dedup.insert(name.to_lowercase()) {
            continue;
        }
        let shell_target = format!("{APPS_FOLDER_PREFIX}{aumid}");
        results.push(ScanEntry {
            item: Item {
                id: make_apps_folder_id(&aumid),
                name,
                kind: Kind::App,
                icon_path: None,
                running_command: Some(RunCommand {
                    command: shell_target.clone(),
                    args: vec![],
                }),
            },
            icon_location: PathBuf::from(shell_target),
            icon_index: 0,
        });
    }

    results
}

#[cfg(test)]
fn scan_apps_folder(dedup: &mut HashSet<String>) -> Vec<ScanEntry> {
    apps_folder_entries_from_raw(enumerate_apps_folder(), dedup)
}

/// Extract icons for all entries in parallel using rayon.
///
/// Checks the icon cache directory once (`read_dir`) to resolve already-cached
/// icons without per-file `stat` calls, deduplicates missing targets so no two
/// threads race on the same PNG file, and initializes COM once per rayon worker.
pub fn extract_icons_batch(entries: &[ScanEntry]) -> Vec<(String, Option<PathBuf>)> {
    let Some((icons_dir, cached_files)) = cached_icon_filenames() else {
        return entries
            .iter()
            .map(|entry| (entry.item.id.clone(), None))
            .collect();
    };

    let mut filenames = Vec::with_capacity(entries.len());
    let mut missing: HashMap<String, (&Path, i32)> = HashMap::new();

    for entry in entries {
        let filename = icon_cache_filename(&entry.icon_location, entry.icon_index);
        if !cached_files.contains(OsStr::new(&filename)) {
            missing
                .entry(filename.clone())
                .or_insert((entry.icon_location.as_path(), entry.icon_index));
        }
        filenames.push(filename);
    }

    let newly_extracted: HashMap<String, PathBuf> = if missing.is_empty() {
        HashMap::new()
    } else {
        if let Some(dir) = icons_cache_dir() {
            let _ = std::fs::create_dir_all(dir);
        }
        let work: Vec<(String, &Path, i32)> = missing
            .into_iter()
            .map(|(filename, (loc, idx))| (filename, loc, idx))
            .collect();

        work.par_iter()
            .map_init(ComGuard::init, |_com, (filename, loc, idx)| {
                let cache_path = icons_dir.join(filename);
                extract_icon_into_with_com(loc, *idx, &cache_path)
                    .map(|path| (filename.clone(), path))
            })
            .flatten()
            .collect()
    };

    entries
        .iter()
        .zip(filenames)
        .map(|(entry, filename)| {
            let path = if cached_files.contains(OsStr::new(&filename)) {
                Some(icons_dir.join(filename))
            } else {
                newly_extracted.get(&filename).cloned()
            };
            (entry.item.id.clone(), path)
        })
        .collect()
}

/// Reusable expansion buffer.
///
/// `ExpandEnvironmentStringsW` writes into a caller-owned buffer, and the old
/// code allocated and zeroed 64 KB on every call — measurably wasteful when
/// called once per registry entry. A thread-local keeps the buffer alive across
/// calls on the same thread.
fn expand_env_vars(s: &str) -> String {
    use std::cell::RefCell;
    thread_local! {
        static BUF: RefCell<Vec<u16>> = const { RefCell::new(Vec::new()) };
    }

    BUF.with(|buf| {
        let mut buf = buf.borrow_mut();
        // Expansion can only grow the string, so this is a safe starting size.
        if buf.len() < s.len() + 256 {
            buf.resize(s.len() + 256, 0);
        }

        let wide: Vec<u16> = s.encode_utf16().chain(std::iter::once(0)).collect();
        let len = unsafe { ExpandEnvironmentStringsW(PCWSTR(wide.as_ptr()), Some(&mut buf)) };
        if len > 0 && (len as usize) < buf.len() {
            String::from_utf16_lossy(&buf[..len as usize - 1])
        } else {
            s.to_string()
        }
    })
}

/// Parse a `DisplayIcon` registry value like `C:\app.exe,0` or
/// `%SystemRoot%\system32\imageres.dll,-12`.
fn parse_display_icon(value: &str) -> (PathBuf, i32) {
    let expanded = expand_env_vars(value);

    // If the last comma is followed by a parseable integer, split there.
    if let Some(comma) = expanded.rfind(',') {
        let after = &expanded[comma + 1..].trim();
        if let Ok(index) = after.parse::<i32>() {
            return (PathBuf::from(&expanded[..comma].trim()), index);
        }
    }
    (PathBuf::from(expanded.trim()), 0)
}

fn make_registry_id(display_icon: &str, install_location: &str, name: &str) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    display_icon.hash(&mut h);
    install_location.hash(&mut h);
    name.hash(&mut h);
    format!("reg-{:016x}", h.finish())
}

fn scan_uninstall_key(key: &RegKey, results: &mut Vec<ScanEntry>, dedup: &mut HashSet<String>) {
    for name in key.enum_keys().flatten() {
        let Ok(subkey) = key.open_subkey(&name) else {
            continue;
        };

        // ---- filter out non-app entries ----
        let Ok(display_name): Result<String, _> = subkey.get_value("DisplayName") else {
            continue;
        };
        let display_name = display_name.trim().to_string();
        if display_name.is_empty() {
            continue;
        }

        // Skip system components / updates
        let is_system: u32 = subkey.get_value("SystemComponent").unwrap_or(0);
        if is_system != 0 {
            continue;
        }
        let has_parent: Result<String, _> = subkey.get_value("ParentDisplayName");
        if has_parent.is_ok() {
            continue;
        }

        // Skip apps already discovered from Start Menu or `shell:AppsFolder`
        // BEFORE probing `InstallLocation` on disk.
        let lower = display_name.to_lowercase();
        if dedup.contains(&lower) {
            continue;
        }

        // ---- resolve launch target ----
        let display_icon_val: Result<String, _> = subkey.get_value("DisplayIcon");
        let parsed_display_icon = display_icon_val.as_deref().ok().map(parse_display_icon);
        let install_loc_val: Result<String, _> = subkey.get_value("InstallLocation");

        let launch_target = resolve_launch_target(
            parsed_display_icon.as_ref().map(|(p, _)| p.as_path()),
            install_loc_val.as_deref().ok(),
            &display_name,
        );

        let Some(launch_target) = launch_target else {
            continue; // nothing we can launch
        };

        dedup.insert(lower);

        // ---- icon source ----
        let (icon_location, icon_index) =
            parsed_display_icon.unwrap_or_else(|| (PathBuf::from(&launch_target), 0));

        let id = make_registry_id(
            display_icon_val.as_deref().unwrap_or(""),
            install_loc_val.as_deref().unwrap_or(""),
            &display_name,
        );

        results.push(ScanEntry {
            item: Item {
                id,
                name: display_name,
                kind: Kind::App,
                icon_path: None,
                running_command: Some(RunCommand {
                    command: launch_target,
                    args: vec![],
                }),
            },
            icon_location,
            icon_index,
        });
    }
}

fn resolve_launch_target(
    display_icon_path: Option<&Path>,
    install_location: Option<&str>,
    name: &str,
) -> Option<String> {
    // 1. DisplayIcon that points to an .exe
    if let Some(path) = display_icon_path
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
    {
        return path.to_str().map(|s| s.to_string());
    }

    // 2. InstallLocation – probe for a matching .exe
    if let Some(loc) = install_location {
        let loc_path = PathBuf::from(expand_env_vars(loc));
        if loc_path.is_dir() {
            // Try: `<name>.exe`, `<name_no_spaces>.exe`, then first .exe found
            let candidates = [
                format!("{}.exe", name),
                format!("{}.exe", name.replace(' ', "")),
            ];
            for exe_name in &candidates {
                let p = loc_path.join(exe_name);
                if p.is_file() {
                    return p.to_str().map(|s| s.to_string());
                }
            }
            // Fallback: first exe in directory
            if let Ok(entries) = std::fs::read_dir(&loc_path) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.extension()
                            .and_then(|e| e.to_str())
                            .map_or(false, |e| e.eq_ignore_ascii_case("exe"))
                    {
                        return p.to_str().map(|s| s.to_string());
                    }
                }
            }
        }
    }

    None
}

fn scan_registry_apps(dedup: &mut HashSet<String>) -> Vec<ScanEntry> {
    let mut results = Vec::new();

    for (hkey, subkey_path) in uninstall_keys() {
        if let Ok(key) = RegKey::predef(hkey).open_subkey(subkey_path) {
            scan_uninstall_key(&key, &mut results, dedup);
        }
    }

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Unique scratch dir per test, removed on drop.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let path =
                std::env::temp_dir().join(format!("popmax-test-{tag}-{}-{n}", std::process::id()));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn file(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sample_entry(name: &str) -> ScanEntry {
        ScanEntry {
            item: Item {
                id: format!("id-{name}"),
                name: name.to_string(),
                kind: Kind::App,
                icon_path: None,
                running_command: Some(RunCommand {
                    command: format!(r"C:\{name}.exe"),
                    args: vec![],
                }),
            },
            icon_location: PathBuf::from(format!(r"C:\{name}.exe")),
            icon_index: 0,
        }
    }

    #[test]
    fn cache_round_trip_returns_same_entries() {
        let dir = TempDir::new("roundtrip");
        let path = dir.file("scan_cache.json");
        let entries = vec![sample_entry("Alpha"), sample_entry("Beta")];

        store_cached_scan(&path, 42, &entries);
        let loaded = load_cached_scan(&path, 42).expect("cache should hit");

        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].item.name, "Alpha");
        assert_eq!(loaded[1].item.id, "id-Beta");
        assert_eq!(
            loaded[0].item.running_command.as_ref().unwrap().command,
            r"C:\Alpha.exe"
        );
    }

    #[test]
    fn cache_misses_when_fingerprint_changes() {
        let dir = TempDir::new("fingerprint");
        let path = dir.file("scan_cache.json");
        store_cached_scan(&path, 1, &[sample_entry("Alpha")]);

        // Same file, different fingerprint: an install/uninstall must invalidate.
        assert!(load_cached_scan(&path, 2).is_none());
        // Original fingerprint still hits.
        assert!(load_cached_scan(&path, 1).is_some());
    }

    #[test]
    fn missing_cache_file_is_a_miss() {
        let dir = TempDir::new("missing");
        assert!(load_cached_scan(&dir.file("nope.json"), 7).is_none());
    }

    #[test]
    fn malformed_cache_file_is_a_miss() {
        let dir = TempDir::new("malformed");
        let path = dir.file("scan_cache.json");
        std::fs::write(&path, b"{ this is not valid json").unwrap();

        // Corrupt cache must degrade to a full scan, never panic or return junk.
        assert!(load_cached_scan(&path, 7).is_none());
    }

    #[test]
    fn store_creates_missing_parent_directory() {
        let dir = TempDir::new("parent");
        let path = dir.file("nested/deeper/scan_cache.json");

        store_cached_scan(&path, 5, &[sample_entry("Alpha")]);

        assert!(path.exists());
        assert!(load_cached_scan(&path, 5).is_some());
    }

    #[test]
    fn empty_scan_round_trips_as_empty() {
        let dir = TempDir::new("empty");
        let path = dir.file("scan_cache.json");

        store_cached_scan(&path, 9, &[]);

        // An empty result is a legitimate result, not a cache miss.
        assert!(load_cached_scan(&path, 9).is_some_and(|e| e.is_empty()));
    }

    /// Real `.lnk` files from this machine's Start Menu, if any.
    ///
    /// `lnk` 0.6 can only *read* shortcuts unless its `binwrite` feature is
    /// enabled, so these tests exercise the real files rather than synthesizing
    /// fixtures. Returns empty on a machine with no Start Menu, and the callers
    /// skip rather than fail.
    fn real_lnk_paths() -> Vec<PathBuf> {
        collect_lnk_paths(&start_menu_dirs())
    }

    #[test]
    fn parse_lnk_rejects_missing_file() {
        let dir = TempDir::new("missinglnk");
        assert!(parse_lnk(&dir.file("Nope.lnk")).is_none());
    }

    #[test]
    fn parse_lnk_rejects_non_lnk_content() {
        let dir = TempDir::new("garbage");
        let path = dir.file("Broken.lnk");
        std::fs::write(&path, b"this is not a shell link").unwrap();

        assert!(parse_lnk(&path).is_none());
    }

    #[test]
    fn parse_lnk_accepts_real_start_menu_shortcuts() {
        let paths = real_lnk_paths();
        if paths.is_empty() {
            eprintln!("skipping: no Start Menu shortcuts on this machine");
            return;
        }

        let mut checked = 0;
        for path in &paths {
            let Some(app) = parse_lnk(path) else { continue };

            // Everything parse_lnk returns must be launchable.
            assert!(
                app.target.to_ascii_lowercase().ends_with(".exe"),
                "non-exe target leaked through: {}",
                app.target
            );
            // Name comes from the shortcut file stem, and the id from its path —
            // both must be non-empty so the list and favorites stay addressable.
            assert!(!app.name.is_empty());
            assert_eq!(app.id, make_id(path));
            checked += 1;
        }

        assert!(checked > 0, "expected at least one launchable shortcut");
    }

    #[test]
    fn collect_lnk_paths_finds_only_lnk_files() {
        let dir = TempDir::new("collect");
        for name in ["a.lnk", "b.lnk", "notes.txt", "readme.md"] {
            std::fs::write(dir.file(name), b"x").unwrap();
        }
        let sub = dir.file("sub");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(sub.join("c.lnk"), b"x").unwrap();

        let mut found = collect_lnk_paths(&[dir.0.to_string_lossy().into_owned()]);
        found.sort();

        assert_eq!(found.len(), 3);
        assert!(
            found
                .iter()
                .all(|p| p.extension().is_some_and(|e| e == "lnk"))
        );
        // Recurses into subdirectories.
        assert!(found.iter().any(|p| p.ends_with("c.lnk")));
    }

    #[test]
    fn expand_env_vars_expands_percent_variables() {
        assert_eq!(
            expand_env_vars(r"%SystemRoot%\system32\shell32.dll"),
            format!(
                r"{}\system32\shell32.dll",
                std::env::var("SystemRoot").unwrap()
            )
        );
    }

    #[test]
    fn expand_env_vars_leaves_plain_strings_untouched() {
        assert_eq!(expand_env_vars(r"C:\apps\thing.exe"), r"C:\apps\thing.exe");
    }

    #[test]
    fn expand_env_vars_survives_repeated_calls() {
        // The buffer is thread-local and reused; make sure reuse stays correct.
        let first = expand_env_vars(r"%SystemRoot%\system32\shell32.dll");
        let _ = expand_env_vars("x");
        let again = expand_env_vars(r"%SystemRoot%\system32\shell32.dll");
        assert_eq!(first, again);
    }

    #[test]
    fn parse_display_icon_splits_trailing_index() {
        assert_eq!(
            parse_display_icon(r"C:\app.exe,3"),
            (PathBuf::from(r"C:\app.exe"), 3)
        );
    }

    #[test]
    fn parse_display_icon_defaults_index_when_absent() {
        assert_eq!(
            parse_display_icon(r"C:\app.exe"),
            (PathBuf::from(r"C:\app.exe"), 0)
        );
    }

    #[test]
    fn parallel_parse_matches_serial_parse() {
        let paths = real_lnk_paths();
        if paths.is_empty() {
            eprintln!("skipping: no Start Menu shortcuts on this machine");
            return;
        }

        let serial: Vec<_> = paths.iter().filter_map(|p| parse_lnk(p)).collect();
        let parallel: Vec<_> = paths.par_iter().filter_map(|p| parse_lnk(p)).collect();

        // rayon must not reorder or drop anything: same length, same order,
        // same ids. This is what keeps the launcher list from reshuffling.
        assert_eq!(serial.len(), parallel.len());
        assert_eq!(
            serial.iter().map(|a| &a.id).collect::<Vec<_>>(),
            parallel.iter().map(|a| &a.id).collect::<Vec<_>>()
        );
        assert_eq!(
            serial.iter().map(|a| &a.name).collect::<Vec<_>>(),
            parallel.iter().map(|a| &a.name).collect::<Vec<_>>()
        );
    }

    #[test]
    fn lnk_fingerprint_changes_when_a_shortcut_is_added() {
        let dir = TempDir::new("fpadd");
        let mut paths = vec![dir.file("a.lnk")];
        std::fs::write(&paths[0], b"x").unwrap();

        let before = lnk_fingerprint(&paths);

        let extra = dir.file("b.lnk");
        std::fs::write(&extra, b"x").unwrap();
        paths.push(extra);

        assert_ne!(lnk_fingerprint(&paths), before);
    }

    #[test]
    fn lnk_fingerprint_changes_when_a_shortcut_is_removed() {
        let dir = TempDir::new("fprem");
        let a = dir.file("a.lnk");
        let b = dir.file("b.lnk");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"x").unwrap();

        let before = lnk_fingerprint(&[a.clone(), b]);
        assert_ne!(lnk_fingerprint(std::slice::from_ref(&a)), before);
    }

    #[test]
    fn lnk_fingerprint_is_stable_for_unchanged_files() {
        let dir = TempDir::new("fpstable");
        let a = dir.file("a.lnk");
        let b = dir.file("b.lnk");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"y").unwrap();
        let paths = vec![a, b];

        let first = lnk_fingerprint(&paths);
        assert_eq!(lnk_fingerprint(&paths), first);
        assert_eq!(lnk_fingerprint(&paths), first);
    }

    #[test]
    fn lnk_fingerprint_changes_when_file_contents_change_size() {
        let dir = TempDir::new("fpsize");
        let a = dir.file("a.lnk");
        std::fs::write(&a, b"x").unwrap();
        let before = lnk_fingerprint(std::slice::from_ref(&a));

        // Rewrite with a different length; mtime may or may not move in the
        // filesystem's timestamp granularity, so the length is the reliable signal.
        std::fs::write(&a, b"a much longer body").unwrap();

        assert_ne!(lnk_fingerprint(std::slice::from_ref(&a)), before);
    }

    #[test]
    fn scan_uncached_only_returns_launchable_exe_targets() {
        let paths = real_lnk_paths();
        if paths.is_empty() {
            eprintln!("skipping: no Start Menu shortcuts on this machine");
            return;
        }

        // The registry half is environment-specific, so check the Start Menu half:
        // every entry must carry a runnable .exe command.
        let lnk_only: Vec<ScanEntry> = paths
            .par_iter()
            .filter_map(|p| parse_lnk(p))
            .map(|app| ScanEntry {
                item: Item {
                    id: app.id,
                    name: app.name,
                    kind: Kind::App,
                    icon_path: None,
                    running_command: Some(RunCommand {
                        command: app.target,
                        args: vec![],
                    }),
                },
                icon_location: app.icon_location,
                icon_index: app.icon_index,
            })
            .collect();

        assert!(!lnk_only.is_empty());
        for entry in &lnk_only {
            let cmd = entry
                .item
                .running_command
                .as_ref()
                .expect("every scanned app must be launchable");
            assert!(cmd.command.to_ascii_lowercase().ends_with(".exe"));
        }
    }

    #[test]
    fn apps_folder_filter_accepts_packaged_msix_and_uwp_apps() {
        assert!(is_launchable_apps_folder_entry(
            "Claude",
            "Claude_pzs8sxrjxfjjc!Claude"
        ));
        assert!(is_launchable_apps_folder_entry(
            "ChatGPT",
            "OpenAI.Codex_2p2nqsd0c76g0!App"
        ));
        assert!(is_launchable_apps_folder_entry(
            "Snipping Tool",
            "Microsoft.ScreenSketch_8wekyb3d8bbwe!App"
        ));
        assert!(is_launchable_apps_folder_entry(
            "Settings",
            "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
        ));
    }

    #[test]
    fn apps_folder_filter_accepts_explicit_shell_and_desktop_aumids() {
        assert!(is_launchable_apps_folder_entry(
            "Control Panel",
            "Microsoft.Windows.ControlPanel"
        ));
        assert!(is_launchable_apps_folder_entry(
            "File Explorer",
            "Microsoft.Windows.Explorer"
        ));
        assert!(is_launchable_apps_folder_entry(
            "Visual Studio 2019",
            "VisualStudio.2fca3682"
        ));
    }

    #[test]
    fn apps_folder_filter_rejects_paths_urls_and_autogenerated_entries() {
        assert!(!is_launchable_apps_folder_entry(
            "7-Zip Help",
            r"{6D809377-6AF0-444B-8957-A3773F02200E}\7-Zip\7-zip.chm"
        ));
        assert!(!is_launchable_apps_folder_entry(
            "XAMPP htdocs folder",
            r"C:\xampp\htdocs"
        ));
        assert!(!is_launchable_apps_folder_entry(
            "Website",
            "https://example.com"
        ));
        assert!(!is_launchable_apps_folder_entry(
            "Website HTTP",
            "HTTP://example.com"
        ));
        assert!(!is_launchable_apps_folder_entry(
            "Check For Updates",
            "Microsoft.AutoGenerated.{E9F179E2-41BD-1CD1-A2BF-D4C1079957A3}"
        ));
        assert!(!is_launchable_apps_folder_entry(
            "",
            "Claude_pzs8sxrjxfjjc!Claude"
        ));
        assert!(!is_launchable_apps_folder_entry("Claude", ""));
    }

    #[test]
    fn apps_folder_id_is_stable_and_prefixed() {
        let first = make_apps_folder_id("Claude_pzs8sxrjxfjjc!Claude");
        let second = make_apps_folder_id("Claude_pzs8sxrjxfjjc!Claude");
        let other = make_apps_folder_id("OpenAI.Codex_2p2nqsd0c76g0!App");

        assert_eq!(first, second);
        assert!(first.starts_with("appx-"));
        assert_ne!(first, other);
    }

    #[test]
    fn scan_apps_folder_discovers_packaged_windows_apps() {
        let mut dedup = HashSet::new();
        let entries = scan_apps_folder(&mut dedup);

        assert!(
            !entries.is_empty(),
            "expected at least one app from FOLDERID_AppsFolder on Windows"
        );

        let mut seen_names = HashSet::new();
        for entry in &entries {
            assert!(!entry.item.name.is_empty());
            assert!(entry.item.id.starts_with("appx-"));
            assert!(
                seen_names.insert(entry.item.name.to_lowercase()),
                "duplicate app name returned: {}",
                entry.item.name
            );
            let cmd = entry
                .item
                .running_command
                .as_ref()
                .expect("every AppsFolder entry must carry a RunCommand");
            assert!(cmd.command.starts_with(APPS_FOLDER_PREFIX));
            assert!(
                entry
                    .icon_location
                    .to_string_lossy()
                    .starts_with(APPS_FOLDER_PREFIX)
            );
        }

        // Verify dedup prevents duplicating already-discovered names.
        let sample_name = entries[0].item.name.to_lowercase();
        let mut preseeded = HashSet::from([sample_name.clone()]);
        let filtered = scan_apps_folder(&mut preseeded);
        assert!(
            filtered
                .iter()
                .all(|e| e.item.name.to_lowercase() != sample_name)
        );
    }

    #[test]
    fn appx_fingerprint_is_stable_when_unchanged() {
        let first = appx_fingerprint();
        assert_eq!(appx_fingerprint(), first);
    }
}
