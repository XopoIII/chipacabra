//! Live macOS Dock icon updates synchronized with the selected mascot color.

use chipacabra_core::brand::IconColor;
use tauri::AppHandle;

/// Updates the macOS Dock icon to match `color` and the active light/dark theme.
#[cfg(target_os = "macos")]
pub(crate) fn apply(app: &AppHandle, color: IconColor, dark_surface: bool) {
    use chipacabra_core::brand::{BadgeLayout, render_badge_rgba};

    const DOCK_SIZE: u32 = 256;
    let rgba = render_badge_rgba(
        DOCK_SIZE,
        BadgeLayout::MacOsDock,
        color.resolve_badge(dark_surface),
    );
    let Some(png_bytes) = encode_rgba_png(&rgba, DOCK_SIZE, DOCK_SIZE) else {
        return;
    };
    let _ = app.run_on_main_thread(move || set_ns_application_icon(&png_bytes));
}

/// No-op on non-macOS platforms where `window.set_icon` updates the taskbar icon.
#[cfg(not(target_os = "macos"))]
pub(crate) fn apply(_app: &AppHandle, _color: IconColor, _dark_surface: bool) {}

#[cfg(target_os = "macos")]
fn encode_rgba_png(rgba: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(rgba).ok()?;
    }
    Some(out)
}

#[cfg(target_os = "macos")]
#[expect(
    unsafe_code,
    reason = "NSApplication::setApplicationIconImage is the only macOS API to update the Dock icon at runtime"
)]
fn set_ns_application_icon(png_bytes: &[u8]) {
    use objc2::{AllocAnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let ns_app = NSApplication::sharedApplication(mtm);
    let data = NSData::with_bytes(png_bytes);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    unsafe { ns_app.setApplicationIconImage(Some(&image)) };
}
