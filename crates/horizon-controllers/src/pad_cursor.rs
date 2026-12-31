//! Geometry and sprite asset for the controller inventory pointer cursor.

/// Atlas sprite identifier expected by `pad_glyph` (kept stable for asset compatibility).
pub const SPRITE: &str = "horizon:gui/controller/crosshair_inv";

/// Drawn size in GUI pixels; the backing texture is 2× this dimension.
pub const DRAWN: f32 = 16.0;

/// Raw PNG bytes packed into the controller glyph atlas.
pub const PNG: &[u8] =
    include_bytes!("../../horizon-client/assets/horizon/textures/gui/controller/crosshair_inv.png");

/// Computes the top-left draw coordinate (GUI pixels) that centers the cursor on `center`.
#[inline]
pub fn origin(center: (f32, f32)) -> (f32, f32) {
    let half = DRAWN * 0.5;
    (center.0 - half, center.1 - half)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_centers_cursor_on_target_point() {
        assert_eq!(origin((8.0, 8.0)), (0.0, 0.0));
        assert_eq!(origin((0.0, 0.0)), (-8.0, -8.0));
        assert_eq!(origin((100.5, 42.25)), (92.5, 34.25));
    }

    #[test]
    fn embedded_png_has_valid_signature() {
        const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
        assert!(PNG.len() > PNG_MAGIC.len());
        assert_eq!(&PNG[..8], PNG_MAGIC);
    }
}
