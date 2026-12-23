// Shared by brand.rs and build.rs via include!(): decodes the base64-embedded
// red Arke-Q icons (arke-q.ico.b64, arke-q-32.png.b64, arke-q-96.png.b64).
// Those .b64 files are the text form of what `cargo run -p genicon` renders
// from arke-q.svg / arke-q-small.svg; regenerate them with:
//   cargo run -p genicon
//   base64 -w 76 crates/app/assets/brand/arke-q.ico > crates/app/assets/brand/arke-q.ico.b64
// (likewise for the two PNGs). They exist so the repo builds even where the
// binary icon files themselves are absent; when the binaries are present
// they are used as-is.
fn decode_base64(text: &str) -> Vec<u8> {
    fn value(byte: u8) -> Option<u32> {
        match byte {
            b'A'..=b'Z' => Some(u32::from(byte - b'A')),
            b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
            b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for byte in text.bytes() {
        if byte == b'=' {
            break;
        }
        let Some(v) = value(byte) else { continue };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}
