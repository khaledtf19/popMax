use crate::{consts::APPS_FOLDER_PREFIX, utils::ComGuard};
use image::{
    ImageEncoder, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
};
use std::{
    collections::{HashSet, hash_map::DefaultHasher},
    ffi::OsString,
    fs::{self, File},
    hash::{Hash, Hasher},
    io::BufWriter,
    path::{Path, PathBuf},
    sync::OnceLock,
};
use widestring::U16CString;
use windows::Win32::{
    Foundation::{HWND, SIZE},
    Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, GetObjectW, HBITMAP, ReleaseDC,
        SelectObject,
    },
    UI::{
        Shell::{
            ExtractIconExW, IShellItemImageFactory, SHCreateItemFromParsingName,
            SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
        },
        WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, GetIconInfo, HICON},
    },
};
use windows::core::PCWSTR;

#[derive(Debug)]
pub struct IconHandle(HICON);

impl IconHandle {
    pub fn raw(&self) -> HICON {
        self.0
    }
    pub fn convert(&self) -> Result<RgbaImage, String> {
        unsafe {
            // -----------------------------
            // Get icon information
            // -----------------------------
            let mut icon_info = std::mem::zeroed();

            GetIconInfo(self.0, &mut icon_info).map_err(|e| format!("GetIconInfo failed: {e}"))?;

            struct IconInfoGuard(windows::Win32::UI::WindowsAndMessaging::ICONINFO);

            impl Drop for IconInfoGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = DeleteObject(self.0.hbmColor);
                        let _ = DeleteObject(self.0.hbmMask);
                    }
                }
            }

            let _guard = IconInfoGuard(icon_info);

            // -----------------------------
            // Get bitmap size
            // -----------------------------
            let mut bitmap = BITMAP::default();

            if GetObjectW(
                icon_info.hbmColor,
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bitmap as *mut _ as _),
            ) == 0
            {
                return Err("GetObjectW failed".into());
            }

            let width = bitmap.bmWidth;
            let height = bitmap.bmHeight;

            // -----------------------------
            // Create DIB
            // -----------------------------
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };

            let mut bits = std::ptr::null_mut();

            let dib = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection failed: {e}"))?;

            struct DibGuard(windows::Win32::Graphics::Gdi::HBITMAP);

            impl Drop for DibGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = DeleteObject(self.0);
                    }
                }
            }

            let _dib_guard = DibGuard(dib);

            // -----------------------------
            // Device contexts
            // -----------------------------
            let screen = GetDC(HWND::default());

            struct DcGuard(HWND, windows::Win32::Graphics::Gdi::HDC);

            impl Drop for DcGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = ReleaseDC(self.0, self.1);
                    }
                }
            }

            let _screen_guard = DcGuard(HWND::default(), screen);

            let mem_dc = CreateCompatibleDC(screen);

            struct MemDcGuard(windows::Win32::Graphics::Gdi::HDC);

            impl Drop for MemDcGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = DeleteDC(self.0);
                    }
                }
            }

            let _mem_guard = MemDcGuard(mem_dc);

            // -----------------------------
            // Select bitmap
            // -----------------------------
            let old = SelectObject(mem_dc, dib);

            struct SelectGuard(
                windows::Win32::Graphics::Gdi::HDC,
                windows::Win32::Graphics::Gdi::HGDIOBJ,
            );

            impl Drop for SelectGuard {
                fn drop(&mut self) {
                    unsafe {
                        let _ = SelectObject(self.0, self.1);
                    }
                }
            }

            let _select_guard = SelectGuard(mem_dc, old);

            // -----------------------------
            // Render icon
            // -----------------------------
            DrawIconEx(mem_dc, 0, 0, self.0, width, height, 0, None, DI_NORMAL)
                .map_err(|e| format!("DrawIconEx failed: {e}"))?;

            // -----------------------------
            // Copy pixels
            // -----------------------------
            let mut buf =
                std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize)
                    .to_vec();

            let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);

            // BGRA -> RGBA
            for pixel in buf.chunks_exact_mut(4) {
                pixel.swap(0, 2);

                if !has_alpha {
                    pixel[3] = 255;
                }
            }

            RgbaImage::from_vec(width as u32, height as u32, buf)
                .ok_or_else(|| "Failed to create image".to_string())
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let img = self.convert()?;
        save_png_fast(&img, path)
    }
}

fn save_png_fast(img: &RgbaImage, path: &Path) -> Result<(), String> {
    let file = File::create(path).map_err(|e| e.to_string())?;
    let writer = BufWriter::new(file);
    let encoder = PngEncoder::new_with_quality(writer, CompressionType::Fast, FilterType::Sub);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| e.to_string())
}

impl Drop for IconHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

fn extract_icon_handle(path: &Path, index: i32) -> Option<IconHandle> {
    let path = path.to_str()?;
    let wide_path = U16CString::from_str(path).ok()?;

    let mut large_icon = HICON::default();

    let extracted = unsafe {
        ExtractIconExW(
            PCWSTR(wide_path.as_ptr()),
            index,
            Some(&mut large_icon),
            None,
            1,
        )
    };

    if extracted == 0 || large_icon.is_invalid() {
        return None;
    }

    Some(IconHandle(large_icon))
}
pub(crate) fn icons_cache_dir() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let local_appdata = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(local_appdata).join("PopMax").join("icons"))
    })
    .as_ref()
}

pub(crate) fn icon_cache_filename(path: &Path, index: i32) -> String {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    index.hash(&mut hasher);
    format!("{:x}.png", hasher.finish())
}

pub(crate) fn cached_icon_filenames() -> Option<(&'static PathBuf, HashSet<OsString>)> {
    let dir = icons_cache_dir()?;
    let mut files = HashSet::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            files.insert(entry.file_name());
        }
    }
    Some((dir, files))
}

fn icon_cache_path(path: &Path, index: i32) -> Option<PathBuf> {
    Some(icons_cache_dir()?.join(icon_cache_filename(path, index)))
}
fn hbitmap_to_rgba(hbitmap: HBITMAP) -> Result<RgbaImage, String> {
    struct BitmapGuard(HBITMAP);
    impl Drop for BitmapGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = DeleteObject(self.0);
            }
        }
    }
    let _bitmap_guard = BitmapGuard(hbitmap);

    unsafe {
        let mut bitmap = BITMAP::default();
        if GetObjectW(
            hbitmap,
            std::mem::size_of::<BITMAP>() as i32,
            Some(&mut bitmap as *mut _ as _),
        ) == 0
        {
            return Err("GetObjectW failed".into());
        }

        let width = bitmap.bmWidth;
        let height = bitmap.bmHeight.abs();
        if width <= 0 || height <= 0 {
            return Err("Invalid bitmap dimensions".into());
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let screen = GetDC(HWND::default());
        struct DcGuard(HWND, windows::Win32::Graphics::Gdi::HDC);
        impl Drop for DcGuard {
            fn drop(&mut self) {
                unsafe {
                    let _ = ReleaseDC(self.0, self.1);
                }
            }
        }
        let _screen_guard = DcGuard(HWND::default(), screen);

        let mut buf = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            screen,
            hbitmap,
            0,
            height as u32,
            Some(buf.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        if lines == 0 {
            return Err("GetDIBits failed".into());
        }

        bgra_to_rgba_in_place(&mut buf);

        RgbaImage::from_vec(width as u32, height as u32, buf)
            .ok_or_else(|| "Failed to create image".to_string())
    }
}

/// Convert a 32-bit BGRA buffer into straight RGBA (un-premultiplying when the
/// buffer uses premultiplied alpha, or setting opaque alpha if the channel is
/// unused).
fn bgra_to_rgba_in_place(buf: &mut [u8]) {
    let has_alpha = buf.chunks_exact(4).any(|p| p[3] != 0);
    let is_premultiplied = has_alpha
        && buf
            .chunks_exact(4)
            .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);

    for pixel in buf.chunks_exact_mut(4) {
        pixel.swap(0, 2);
        if !has_alpha {
            pixel[3] = 255;
        } else if is_premultiplied && pixel[3] > 0 && pixel[3] < 255 {
            let a = pixel[3] as u32;
            for channel in &mut pixel[..3] {
                *channel = ((*channel as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
}

fn extract_shell_item_image_with_com(shell_path: &str) -> Option<RgbaImage> {
    let wide = U16CString::from_str(shell_path).ok()?;

    let factory: IShellItemImageFactory =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()? };

    let size = SIZE { cx: 64, cy: 64 };
    let hbitmap = unsafe {
        factory
            .GetImage(size, SIIGBF_BIGGERSIZEOK | SIIGBF_ICONONLY)
            .or_else(|_| factory.GetImage(size, SIIGBF_BIGGERSIZEOK))
            .ok()?
    };

    hbitmap_to_rgba(hbitmap).ok()
}

/// Extract an icon into `cache_path`, assuming the parent directory already
/// exists and COM is initialized on the calling thread.
pub(crate) fn extract_icon_into_with_com(
    path: &Path,
    index: i32,
    cache_path: &Path,
) -> Option<PathBuf> {
    if let Some(shell_path) = path.to_str().filter(|s| s.starts_with(APPS_FOLDER_PREFIX)) {
        let img = extract_shell_item_image_with_com(shell_path)?;
        save_png_fast(&img, cache_path).ok()?;
        return Some(cache_path.to_path_buf());
    }

    let icon = extract_icon_handle(path, index)?;
    icon.save(cache_path).ok()?;
    Some(cache_path.to_path_buf())
}

pub fn extract_icon(path: &Path, index: i32) -> Option<PathBuf> {
    let cache_path = icon_cache_path(path, index)?;
    if cache_path.exists() {
        return Some(cache_path);
    }

    if let Some(parent) = cache_path.parent() {
        fs::create_dir_all(parent).ok()?;
    }

    let _com = ComGuard::init();
    extract_icon_into_with_com(path, index, &cache_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgra_to_rgba_unpremultiplies_premultiplied_pixels() {
        // 50% alpha (128): premultiplied BGRA (0, 64, 128, 128) -> straight RGBA (~255, ~128, 0, 128)
        let mut buf = [0u8, 64, 128, 128];
        bgra_to_rgba_in_place(&mut buf);
        assert_eq!(buf[0], 255);
        assert_eq!(buf[1], 128);
        assert_eq!(buf[2], 0);
        assert_eq!(buf[3], 128);
    }

    #[test]
    fn bgra_to_rgba_preserves_straight_alpha_pixels() {
        // Channel exceeds alpha -> straight alpha; only B/R swap should happen.
        let mut buf = [10u8, 20, 200, 100];
        bgra_to_rgba_in_place(&mut buf);
        assert_eq!(buf, [200, 20, 10, 100]);
    }

    #[test]
    fn bgra_to_rgba_sets_opaque_alpha_when_channel_is_zero() {
        let mut buf = [10u8, 20, 30, 0, 40, 50, 60, 0];
        bgra_to_rgba_in_place(&mut buf);
        assert_eq!(buf, [30, 20, 10, 255, 60, 50, 40, 255]);
    }

    #[test]
    fn extract_icon_extracts_and_caches_apps_folder_icon() {
        let entries = crate::scanner::scan_apps_fast();
        let packaged: Vec<_> = entries
            .into_iter()
            .filter(|e| {
                e.icon_location
                    .to_string_lossy()
                    .starts_with(APPS_FOLDER_PREFIX)
            })
            .take(8)
            .collect();
        if packaged.is_empty() {
            eprintln!("skipping: no AppsFolder entries discovered");
            return;
        }

        let results = crate::scanner::extract_icons_batch(&packaged);
        assert_eq!(results.len(), packaged.len());

        let extracted_count = results
            .iter()
            .filter_map(|(_, path)| path.as_ref())
            .inspect(|cached| {
                assert!(cached.exists());
                let img = image::open(cached).expect("cached icon should be a valid PNG");
                assert!(img.width() > 0 && img.height() > 0);
            })
            .count();
        assert!(
            extracted_count > 0,
            "expected Shell icon extraction to succeed for at least one AppsFolder app"
        );
    }
}
