use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};

/// Initializes COM (STA) on the current thread and pairs it with `CoUninitialize`
/// on drop whenever this guard incremented the thread's COM initialization count.
pub(crate) struct ComGuard(bool);

impl ComGuard {
    pub(crate) fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

/// Config/settings directory (e.g. `%LOCALAPPDATA%/PopMax`)
pub fn get_load_path() -> Option<PathBuf> {
    let local_appdata = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(local_appdata).join("PopMax"))
}

/// Directory where the executable lives — assets are shipped alongside it.
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()?
        .parent()
        .map(Path::to_path_buf)
}

/// Resolve a path relative to the executable's directory.
pub fn asset_path(relative: &str) -> Option<PathBuf> {
    exe_dir().map(|d| d.join(relative))
}
