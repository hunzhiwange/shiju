use base64::Engine;
use std::io::Cursor;

pub const CUSTOM_ICON_PREFIX: &str = "data:image/png;base64,";
pub const MAX_CUSTOM_ICON_LENGTH: usize = 64 * 1024;
const MAX_CUSTOM_ICON_DIMENSION: u32 = 256;
const DECODE_LIMIT_BYTES: usize = 1024 * 1024;

pub fn is_valid_custom_icon(icon: &str) -> bool {
    if icon.len() > MAX_CUSTOM_ICON_LENGTH {
        return false;
    }
    let Some(encoded) = icon.strip_prefix(CUSTOM_ICON_PREFIX) else {
        return false;
    };
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
        return false;
    };
    let decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes.as_slice()),
        png::Limits { bytes: DECODE_LIMIT_BYTES },
    );
    let Ok(mut reader) = decoder.read_info() else {
        return false;
    };
    let (width, height) = reader.info().size();
    if width == 0
        || height == 0
        || width > MAX_CUSTOM_ICON_DIMENSION
        || height > MAX_CUSTOM_ICON_DIMENSION
    {
        return false;
    }
    let Some(size) = reader.output_buffer_size() else {
        return false;
    };
    let mut buf = vec![0; size];
    reader.next_frame(&mut buf).is_ok() && reader.finish().is_ok()
}
