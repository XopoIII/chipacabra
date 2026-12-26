//! Regenerates pixel-crisp SVG brand assets from `chipacabra_core::brand`.
//!
//! Run from the repository root via:
//! `cargo run --quiet -p chipacabra-core --example gen_brand_assets`

use std::path::Path;

use chipacabra_core::brand::{
    BadgeLayout, IconColor, RenderMode, render_app_icon_svg, render_compact_svg,
};

fn write_asset(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
    }
    std::fs::write(path, content)
        .map_err(|error| format!("cannot write {}: {error}", path.display()))
}

fn run() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "cannot locate repository root".to_owned())?;

    let icons = root.join("crates/chipacabra-gui/icons");
    write_asset(
        &icons.join("icon.svg"),
        &render_app_icon_svg(
            BadgeLayout::Standard,
            RenderMode::Color(IconColor::Mint.palette()),
        ),
    )?;
    write_asset(
        &icons.join("icon-macos.svg"),
        &render_app_icon_svg(
            BadgeLayout::MacOsDock,
            RenderMode::Color(IconColor::Mint.palette()),
        ),
    )?;
    write_asset(
        &icons.join("icon-coral.svg"),
        &render_app_icon_svg(
            BadgeLayout::Standard,
            RenderMode::Color(IconColor::Coral.palette()),
        ),
    )?;
    write_asset(
        &icons.join("icon-blue.svg"),
        &render_app_icon_svg(
            BadgeLayout::Standard,
            RenderMode::Color(IconColor::Blue.palette()),
        ),
    )?;
    write_asset(
        &icons.join("icon-mono-dark.svg"),
        &render_app_icon_svg(
            BadgeLayout::Standard,
            RenderMode::monochrome_for_surface(true),
        ),
    )?;
    write_asset(
        &icons.join("icon-mono-light.svg"),
        &render_app_icon_svg(
            BadgeLayout::Standard,
            RenderMode::monochrome_for_surface(false),
        ),
    )?;

    let site_public = root.join("site/public");
    write_asset(
        &site_public.join("favicon.svg"),
        &render_compact_svg(true, RenderMode::Color(IconColor::Mint.palette())),
    )?;

    let site_assets = root.join("site/src/assets");
    write_asset(
        &site_assets.join("icon.svg"),
        &render_app_icon_svg(
            BadgeLayout::Standard,
            RenderMode::Color(IconColor::Mint.palette()),
        ),
    )?;
    write_asset(
        &site_assets.join("logo-light.svg"),
        &render_compact_svg(false, RenderMode::monochrome_for_surface(false)),
    )?;
    write_asset(
        &site_assets.join("logo-dark.svg"),
        &render_compact_svg(false, RenderMode::Color(IconColor::Mint.palette())),
    )?;

    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("gen_brand_assets: {error}");
        std::process::exit(1);
    }
}
