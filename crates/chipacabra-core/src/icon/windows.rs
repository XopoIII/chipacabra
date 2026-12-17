//! Windows icon extraction through the shell and GDI.

#![expect(unsafe_code, reason = "Win32 icon extraction uses GDI handles")]

use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt as _;
use std::path::Path;

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, SelectObject,
};
use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGetFileInfoW};
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

use crate::model::InstalledApp;

/// Width, height and RGBA pixels of an extracted icon.
type RgbaIcon = (u32, u32, Vec<u8>);

/// Returns a cached 64x64 PNG for an installed executable's icon.
pub(super) fn icon_png(app: &InstalledApp) -> Option<Vec<u8>> {
    let source = app
        .install
        .executable
        .clone()
        .filter(|path| path.is_file())
        .or_else(|| app.install.location.clone().filter(|path| path.is_file()))?;
    let key = super::cache_key("win", &source);
    let cache = super::cache_path(&key);
    if let Ok(bytes) = std::fs::read(&cache)
        && !bytes.is_empty()
    {
        return Some(bytes);
    }
    let (width, height, rgba) = extract_icon(&source)?;
    let png = super::encode_png(width, height, &rgba)?;
    if let Some(parent) = cache.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&cache, &png);
    Some(png)
}

/// Extracts the large shell icon of a file and converts it to RGBA pixels.
fn extract_icon(path: &Path) -> Option<RgbaIcon> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let mut info: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let result = unsafe {
        SHGetFileInfoW(
            wide.as_ptr(),
            0,
            std::ptr::from_mut(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if result == 0 || info.hIcon.is_null() {
        return None;
    }
    let pixels = unsafe { icon_rgba(info.hIcon) };
    unsafe {
        DestroyIcon(info.hIcon);
    }
    pixels
}

/// Converts an `HICON` to a top-down RGBA buffer.
unsafe fn icon_rgba(icon: HICON) -> Option<RgbaIcon> {
    let mut icon_info: ICONINFO = unsafe { std::mem::zeroed() };
    if unsafe { GetIconInfo(icon, std::ptr::from_mut(&mut icon_info)) } == 0 {
        return None;
    }
    let result = unsafe { bitmap_rgba(icon_info.hbmColor) };
    if !icon_info.hbmColor.is_null() {
        unsafe {
            DeleteObject(icon_info.hbmColor);
        }
    }
    if !icon_info.hbmMask.is_null() {
        unsafe {
            DeleteObject(icon_info.hbmMask);
        }
    }
    result
}

/// Reads a 32-bit color bitmap into RGBA.
unsafe fn bitmap_rgba(bitmap: windows_sys::Win32::Graphics::Gdi::HBITMAP) -> Option<RgbaIcon> {
    if bitmap.is_null() {
        return None;
    }
    let mut source: BITMAP = unsafe { std::mem::zeroed() };
    // SAFETY: `bitmap` is a valid HBITMAP and `source` is writable.
    let read = unsafe {
        GetObjectW(
            bitmap,
            i32::try_from(size_of::<BITMAP>()).unwrap_or(i32::MAX),
            (&raw mut source).cast::<c_void>(),
        )
    };
    if read == 0 || source.bmWidth <= 0 || source.bmHeight <= 0 {
        return None;
    }
    let width = source.bmWidth as u32;
    let height = source.bmHeight.unsigned_abs();
    let screen = unsafe { GetDC(std::ptr::null_mut()) };
    if screen.is_null() {
        return None;
    }
    let mem = unsafe { CreateCompatibleDC(screen) };
    if mem.is_null() {
        unsafe {
            ReleaseDC(std::ptr::null_mut(), screen);
        }
        return None;
    }
    let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: source.bmWidth,
        biHeight: -source.bmHeight,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        biSizeImage: 0,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };
    let mut pixels = vec![0_u8; (width * height * 4) as usize];
    // SAFETY: both DCs and the bitmap come from GDI calls above.
    let previous = unsafe { SelectObject(mem, bitmap) };
    let lines = unsafe {
        GetDIBits(
            mem,
            bitmap,
            0,
            height,
            pixels.as_mut_ptr().cast::<c_void>(),
            std::ptr::from_mut(&mut info),
            DIB_RGB_COLORS,
        )
    };
    unsafe {
        if !previous.is_null() {
            SelectObject(mem, previous);
        }
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), screen);
    }
    if lines == 0 {
        return None;
    }
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0);
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let (blue, green, red, alpha) = (pixel[0], pixel[1], pixel[2], pixel[3]);
        pixel[0] = red;
        pixel[1] = green;
        pixel[2] = blue;
        pixel[3] = if has_alpha { alpha } else { 255 };
    }
    Some((width, height, pixels))
}
