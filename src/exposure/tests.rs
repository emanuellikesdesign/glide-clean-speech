use super::*;

/// A 200×100 BGRA frame: light background with dark "text" bars
/// starting `scroll` px down, plus deterministic noise.
fn frame(scroll: usize, seed: u32) -> Vec<u8> {
    let (w, h) = (200usize, 100usize);
    let mut x = seed.max(1);
    let mut px = vec![0u8; w * h * 4];
    for y in 0..h {
        for c in 0..w {
            let text = (y + 100 - scroll % 100) % 12 < 5 && (c * 7 + y / 12 * 13) % 40 < 30;
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            let noise = (x % 5) as i32 - 2;
            let v = (if text { 60 } else { 235 } + noise) as u8;
            px[(y * w + c) * 4..][..4].copy_from_slice(&[v, v, v, 255]);
        }
    }
    px
}

fn patch(px: &[u8]) -> Patch {
    Patch::from_bgra(px, 200, 100, 800, Rect::new(0.1, 0.1, 0.8, 0.8)).unwrap()
}

#[test]
fn same_content_with_noise_matches() {
    let (a, b) = (patch(&frame(0, 1)), patch(&frame(0, 99)));
    assert!(similarity(&a, &b) > 0.95, "{}", similarity(&a, &b));
    assert!(histogram_overlap(&a, &b) > 0.95);
    assert!(matches(&a, &b));
}

#[test]
fn scrolled_content_is_flagged() {
    let a = patch(&frame(0, 1));
    let b = patch(&frame(6, 2));
    assert!(!matches(&a, &b), "ssim {}", similarity(&a, &b));
}

#[test]
fn brightness_change_is_flagged() {
    let a = patch(&[200u8, 200, 200, 255].repeat(200 * 100));
    let b = patch(&[100u8, 100, 100, 255].repeat(200 * 100));
    assert!(!matches(&a, &b));
    let c = patch(&[201u8, 199, 200, 255].repeat(200 * 100));
    assert!(matches(&a, &c));
}

#[test]
fn grouping_merges_short_gaps() {
    assert_eq!(group(&[100.0, 200.0, 400.0, 900.0], 2000.0), vec![(100.0, 500.0), (900.0, 1000.0)]);
    assert_eq!(group(&[1900.0], 1950.0), vec![(1900.0, 1950.0)]);
    assert!(group(&[], 1000.0).is_empty());
}

#[test]
fn only_hiding_masks_are_checked() {
    assert!(hides(MaskKind::Blur) && hides(MaskKind::Pixelate) && !hides(MaskKind::Highlight));
}
