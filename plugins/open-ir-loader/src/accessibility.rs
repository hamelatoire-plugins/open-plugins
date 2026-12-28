//! The contrast arithmetic for the editor (ADR 0015).
//!
//! The checks on the colours live here, away from the painting. Their tests sit in `editor.rs`,
//! beside the colours, so they read the real constants.

#[cfg(test)]
/// WCAG 2.x relative luminance of an sRGB colour.
pub fn luminance(c: [u8; 3]) -> f64 {
    let lin = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

#[cfg(test)]
/// WCAG contrast ratio between two colours, from 1 to 21.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
/// The smallest neutral grey whose contrast reaches `target` on every background, if any.
pub fn smallest_grey_for(target: f64, backgrounds: &[[u8; 3]]) -> Option<u8> {
    (0..=255u8).find(|&g| backgrounds.iter().all(|&bg| contrast([g, g, g], bg) >= target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_on_white_is_21_to_1() {
        assert!((contrast([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 0.01);
    }

    #[test]
    fn the_smallest_grey_that_passes_aa_on_a_dark_panel_is_found() {
        // Against black only, 4.5:1 needs a grey of about 118.
        let g = smallest_grey_for(4.5, &[[0, 0, 0]]).unwrap();
        assert!(contrast([g, g, g], [0, 0, 0]) >= 4.5);
        assert!(contrast([g - 1, g - 1, g - 1], [0, 0, 0]) < 4.5);
    }
}
