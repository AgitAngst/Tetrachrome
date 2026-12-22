const WINDOW: &[u8] = include_bytes!("../assets/icon/tetrachrome-256.png");
pub fn window() -> image::RgbaImage {
    image::load_from_memory(WINDOW).expect("icon PNG decodes").into_rgba8()
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_icon_is_a_256_square() {
        let icon = window();
        assert_eq!(icon.dimensions(), (256, 256));
        assert_eq!(icon.as_raw().len(), 256 * 256 * 4);
        // Плитка залита в центре, а углы скруглены и прозрачны.
        assert_eq!(icon.as_raw()[(128 * 256 + 128) * 4 + 3], 255);
        assert_eq!(icon.as_raw()[3], 0);
    }
}
