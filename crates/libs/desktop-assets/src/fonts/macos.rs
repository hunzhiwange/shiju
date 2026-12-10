use std::borrow::Cow;
use std::ffi::{CStr, c_char, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::OnceLock;

use iced::advanced::graphics::text::{cosmic_text, font_system};
use unicode_script::Script;

use super::{BUNDLED_UI_FONT, NOTO_SANS_CJK_SC_BOLD, NOTO_SANS_CJK_SC_REGULAR};
use cosmic_text::fontdb::{Database, FaceInfo, Source, Style, Weight};
use cosmic_text::skrifa::{FontRef, MetadataProvider, Tag};
use cosmic_text::{Fallback, FontSystem, PlatformFallback};

const PING_FANG_SC: &str = "PingFang SC";
const PING_FANG_TC: &str = "PingFang TC";
const PING_FANG_HK: &str = "PingFang HK";
const PING_FANG_FAMILIES: &[&str] = &[PING_FANG_SC, PING_FANG_TC, PING_FANG_HK];
static SYSTEM_UI_FAMILY: OnceLock<Option<String>> = OnceLock::new();

struct UiFallback(Vec<&'static str>);

impl Fallback for UiFallback {
    fn common_fallback(&self) -> &[&'static str] {
        &self.0
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        PlatformFallback.forbidden_fallback()
    }

    fn script_fallback(&self, script: Script, locale: &str) -> &[&'static str] {
        match PlatformFallback.script_fallback(script, locale) {
            [PING_FANG_SC] => &[PING_FANG_SC, BUNDLED_UI_FONT],
            [PING_FANG_TC] => &[PING_FANG_TC, BUNDLED_UI_FONT],
            [PING_FANG_HK] => &[PING_FANG_HK, BUNDLED_UI_FONT],
            families => families,
        }
    }
}

pub(super) fn configure_macos_ui_fonts() {
    SYSTEM_UI_FAMILY.get_or_init(configure_font_database);
}

pub(super) fn system_ui_family() -> Option<&'static str> {
    SYSTEM_UI_FAMILY.get().and_then(Option::as_deref)
}

fn configure_font_database() -> Option<String> {
    let mut fonts = font_system().write().ok()?;
    fonts.load_font(Cow::Borrowed(NOTO_SANS_CJK_SC_REGULAR));
    fonts.load_font(Cow::Borrowed(NOTO_SANS_CJK_SC_BOLD));
    let raw = fonts.raw();
    let locale = raw.locale().to_owned();
    let db = raw.db_mut();
    let system_family = system_font_path().and_then(|path| {
        if !db.faces().any(|face| font_file(face) == Some(path.as_path())) {
            db.load_font_file(&path).ok()?;
        }
        let face = db
            .faces()
            .filter(|face| {
                font_file(face) == Some(path.as_path())
                    && face.style == Style::Normal
                    && !face.monospaced
            })
            .min_by_key(|face| face.weight.0.abs_diff(Weight::NORMAL.0))?;
        face.families.first().map(|(family, _)| family.clone())
    });

    if !db.faces().any(|face| has_family(face, PING_FANG_SC))
        && let Some(path) = ping_fang_path()
    {
        // Recent macOS versions place PingFang outside fontdb's system-font directories.
        let _ = db.load_font_file(path);
    }

    remove_unsupported_ping_fang_faces(db);

    let family = system_family.as_deref().unwrap_or(BUNDLED_UI_FONT);
    let faces: Vec<_> = db
        .faces()
        .filter(|face| {
            has_family(face, family) || PING_FANG_FAMILIES.iter().any(|name| has_family(face, name))
        })
        .cloned()
        .collect();
    for face in faces {
        register_variable_weights(db, face);
    }
    register_bundled_fallback_weights(db);
    db.set_sans_serif_family(family);
    let db = std::mem::take(db);
    let mut common = PlatformFallback.common_fallback().to_vec();
    let cjk_position = common.iter().position(|&name| name == "Arial Unicode MS");
    common.insert(cjk_position.unwrap_or(common.len()), BUNDLED_UI_FONT);
    *raw = FontSystem::new_with_locale_and_db_and_fallback(locale, db, UiFallback(common));
    system_family
}

fn remove_unsupported_ping_fang_faces(db: &mut Database) {
    // macOS can expose PingFang faces whose Apple-specific outlines are unavailable to Swash.
    let unsupported: Vec<_> = db
        .faces()
        .filter(|face| face.families.iter().any(|(name, _)| name.contains("PingFang")))
        .map(|face| face.id)
        .filter(|&id| {
            db.with_face_data(id, |data, index| {
                FontRef::from_index(data, index)
                    .is_ok_and(|font| font.outline_glyphs().format().is_some())
            }) != Some(true)
        })
        .collect();
    for id in unsupported {
        db.remove_face(id);
    }
}

fn register_bundled_fallback_weights(db: &mut Database) {
    let upright: Vec<_> = db
        .faces()
        .filter(|face| face.style == Style::Normal && has_family(face, BUNDLED_UI_FONT))
        .cloned()
        .collect();
    // Cosmic Text requires an exact weight and style when choosing script fallbacks.
    // Chinese glyphs stay upright in italic runs and use the nearest bundled weight.
    for weight in (100..=900).step_by(100).map(Weight) {
        let Some(face) = upright.iter().min_by_key(|face| face.weight.0.abs_diff(weight.0)) else {
            return;
        };
        if weight != face.weight {
            db.push_face_info(FaceInfo { weight, ..face.clone() });
        }
        db.push_face_info(FaceInfo { weight, style: Style::Italic, ..face.clone() });
    }
}

fn font_file(face: &FaceInfo) -> Option<&Path> {
    match &face.source {
        Source::File(path) | Source::SharedFile(path, _) => Some(path),
        Source::Binary(_) => None,
    }
}

fn has_family(face: &FaceInfo, family: &str) -> bool {
    face.families.iter().any(|(name, _)| name == family)
}

fn register_variable_weights(db: &mut Database, face: FaceInfo) {
    let is_variable = db.with_face_data(face.id, |data, index| {
        FontRef::from_index(data, index)
            .ok()
            .and_then(|font| font.axes().get_by_tag(Tag::new(b"wght")))
            .is_some()
    });
    if is_variable != Some(true) {
        return;
    }

    // Cosmic Text matches by weight before shaping, even for variable fonts.
    // Register the UI weights so SF Pro and PingFang also match bold and medium text.
    let family = &face.families[0].0;
    for weight in (100..=900).step_by(100).map(Weight) {
        if !db.faces().any(|other| {
            other.weight == weight
                && other.style == face.style
                && other.stretch == face.stretch
                && has_family(other, family)
        }) {
            db.push_face_info(FaceInfo { weight, ..face.clone() });
        }
    }
}

type CfRef = *const c_void;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    static kCTFontURLAttribute: CfRef;
    fn CTFontCreateUIFontForLanguage(ui_type: u32, size: f64, language: CfRef) -> CfRef;
    fn CTFontCreateWithName(name: CfRef, size: f64, matrix: CfRef) -> CfRef;
    fn CTFontCopyAttribute(font: CfRef, attribute: CfRef) -> CfRef;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(allocator: CfRef, value: *const c_char, encoding: u32) -> CfRef;
    fn CFURLGetFileSystemRepresentation(
        url: CfRef,
        resolve_base: u8,
        buffer: *mut u8,
        len: isize,
    ) -> u8;
    fn CFRelease(value: CfRef);
}

fn system_font_path() -> Option<PathBuf> {
    const SYSTEM_UI_FONT: u32 = 2; // kCTFontUIFontSystem
    // SAFETY: A null language requests the default language, and a zero size uses the default size.
    let font = unsafe { CTFontCreateUIFontForLanguage(SYSTEM_UI_FONT, 0.0, ptr::null()) };
    take_font_path(font)
}

fn ping_fang_path() -> Option<PathBuf> {
    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
    // SAFETY: The input is a NUL-terminated UTF-8 string and the default allocator accepts null.
    let name =
        unsafe { CFStringCreateWithCString(ptr::null(), c"PingFangSC-Regular".as_ptr(), UTF8) };
    if name.is_null() {
        return None;
    }
    // SAFETY: `name` is live for the call and a null matrix selects the default transform.
    let font = unsafe {
        let font = CTFontCreateWithName(name, 0.0, ptr::null());
        CFRelease(name);
        font
    };
    take_font_path(font)
}

fn take_font_path(font: CfRef) -> Option<PathBuf> {
    if font.is_null() {
        return None;
    }
    // SAFETY: Callers transfer ownership of a CTFont. Its URL attribute, if present, is a CFURL.
    unsafe {
        let url = CTFontCopyAttribute(font, kCTFontURLAttribute);
        CFRelease(font);
        if url.is_null() {
            return None;
        }
        let mut bytes = [0; 4096];
        let copied =
            CFURLGetFileSystemRepresentation(url, 1, bytes.as_mut_ptr(), bytes.len() as isize);
        CFRelease(url);
        if copied == 0 {
            return None;
        }
        let path = CStr::from_bytes_until_nul(&bytes).ok()?;
        Some(PathBuf::from(std::ffi::OsStr::from_bytes(path.to_bytes())))
    }
}
