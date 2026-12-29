//! Generate macOS icons from the 1024 px artwork, including its transparent inset.

fn artwork() -> image::RgbaImage {
    image::load_from_memory(include_bytes!("../../assets/app-icon.png"))
        .expect("embedded app icon must be a PNG")
        .into_rgba8()
}

fn resize(icon: &image::RgbaImage, size: u32) -> image::RgbaImage {
    image::imageops::resize(icon, size, size, image::imageops::FilterType::Lanczos3)
}

pub fn render(size: u32) -> Vec<u8> {
    resize(&artwork(), size).into_raw()
}

/// Write all sizes Apple's iconutil expects.
pub fn write_iconset(dir: &std::path::Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir)?;
    let icon = artwork();
    for base in [16, 32, 128, 256, 512] {
        for (scale, suffix) in [(1, ""), (2, "@2x")] {
            let name = format!("icon_{base}x{base}{suffix}.png");
            resize(&icon, base * scale).save(dir.join(name))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_transparent_corners_and_opaque_centre() {
        let s = 64;
        let px = super::render(s);
        let at = |x: u32, y: u32| px[((y * s + x) * 4 + 3) as usize];
        assert_eq!(at(0, 0), 0);
        assert_eq!(at(s / 2, s / 2), 255);
    }

    /// Nothing past the tile's edge, or macOS frames the icon in a grey tile.
    #[test]
    fn icon_is_clear_outside_the_tile() {
        let icon = super::artwork();
        assert_eq!(icon.dimensions(), (1024, 1024));
        for (x, y, pixel) in icon.enumerate_pixels() {
            if !(100..924).contains(&x) || !(100..924).contains(&y) {
                assert_eq!(pixel[3], 0, "alpha at {x},{y}");
            }
        }
        for (x, y) in [(140, 140), (884, 884)] {
            assert_eq!(icon.get_pixel(x, y)[3], 0);
        }
    }

    #[test]
    fn icon_has_no_purple() {
        let px = super::render(256);
        let purple = px
            .chunks_exact(4)
            .filter(|p| p[3] > 32)
            .filter(|p| {
                let (r, g, b) = (p[0] as i32, p[1] as i32, p[2] as i32);
                b > 70 && b - g > 30 && b - r > -40 && r - g > 10
            })
            .count();
        assert_eq!(purple, 0, "{purple} purple pixels");
    }
}
