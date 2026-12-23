//! Arke-Q's mark in the UI: 16 px at the top of the sidebar and a larger one on the About page.
//!
//! The mark is multi-color, so it is a PNG (`cargo run -p genicon` renders it from the SVGs at 2x)
//! rather than an SVG drawn as a one-color mask like the UI icons. The PNGs are embedded as
//! base64 text (assets/brand/*.b64) so the build needs no binary icon files in the repo.

use std::sync::{Arc, LazyLock};

use gpui::{AnyElement, Image, ImageFormat, IntoElement, ParentElement, Styled, div, img};

use crate::theme;

include!("../assets/brand/base64_decode.rs");

static SMALL: LazyLock<Arc<Image>> = LazyLock::new(|| {
    png(&decode_base64(include_str!(
        "../assets/brand/arke-q-32.png.b64"
    )))
});
static LARGE: LazyLock<Arc<Image>> = LazyLock::new(|| {
    png(&decode_base64(include_str!(
        "../assets/brand/arke-q-96.png.b64"
    )))
});

/// The 96 px mark as PNG bytes (Linux tray icon), decoded from the embedded
/// base64 copy.
pub(crate) fn icon_png_96() -> &'static [u8] {
    static BYTES: LazyLock<Vec<u8>> =
        LazyLock::new(|| decode_base64(include_str!("../assets/brand/arke-q-96.png.b64")));
    &BYTES
}

/// The Windows .ico bytes (Linux menu icons are its PNG images), decoded
/// from the embedded base64 copy.
pub(crate) fn icon_ico() -> &'static [u8] {
    static BYTES: LazyLock<Vec<u8>> =
        LazyLock::new(|| decode_base64(include_str!("../assets/brand/arke-q.ico.b64")));
    &BYTES
}

fn png(bytes: &[u8]) -> Arc<Image> {
    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()))
}

/// Sidebar mark: 16 px, centered on the sidebar's icon column (the Home row and the tree icons
/// below it), with a little more room before the back button than between the nav buttons.
pub(crate) fn sidebar_mark() -> impl IntoElement {
    div()
        .flex_none()
        .ml(theme::s_4())
        .mr(theme::s_8())
        .child(img(SMALL.clone()).size(theme::icon()))
}

/// About page mark, shown next to the app name and version. 62 px: the drawing sits within its
/// canvas with more room around it since it was centered for the taskbar (#1012), and at 56 px it
/// looked smaller than before; 62 gives it the area it had (its box 88×73 of 96 against 93×84).
pub(crate) fn about_mark() -> AnyElement {
    img(LARGE.clone())
        .size(crate::theme::scaled_px(62.))
        .flex_none()
        .into_any_element()
}
