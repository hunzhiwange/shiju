use iced::{Color, widget::image};
use once_cell::sync::Lazy;
use parking_lot::Mutex;
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock};

pub(crate) const NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES: usize = 512;

static EMPTY_FONTDB: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();

struct BoundedImageCache {
    entries: HashMap<String, image::Handle>,
    order: VecDeque<String>,
    max_entries: usize,
}

impl BoundedImageCache {
    fn new(max_entries: usize) -> Self {
        Self { entries: HashMap::new(), order: VecDeque::new(), max_entries }
    }

    fn get(&self, key: &str) -> Option<&image::Handle> {
        self.entries.get(key)
    }

    fn insert(&mut self, key: String, handle: image::Handle) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key, handle);
            return;
        }
        while self.entries.len() >= self.max_entries {
            if let Some(evicted) = self.order.pop_front() {
                self.entries.remove(&evicted);
            } else {
                self.entries.clear();
                break;
            }
        }
        self.order.push_back(key.clone());
        self.entries.insert(key, handle);
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

static NAMED_ICON_IMAGES: Lazy<Mutex<BoundedImageCache>> =
    Lazy::new(|| Mutex::new(BoundedImageCache::new(NAMED_ICON_IMAGE_CACHE_MAX_ENTRIES)));

#[derive(Debug, Clone, Deserialize)]
pub struct NamedIconFamily {
    pub family: String,
    pub icons: Vec<String>,
}

static NAMED_ICON_CATALOG: Lazy<Vec<NamedIconFamily>> = Lazy::new(|| {
    serde_json::from_str(super::named_icon_generated::NAMED_ICON_CATALOG_JSON).unwrap_or_default()
});

fn sanitize_icon_token(value: &str) -> Option<String> {
    let trimmed = value.trim().trim_end_matches(".svg");
    if trimmed.is_empty() {
        return None;
    }
    let mut normalized = String::with_capacity(trimmed.len());
    let mut previous_separator = false;
    for ch in trimmed.chars() {
        if ch.is_ascii_alphanumeric() {
            normalized.push(ch.to_ascii_lowercase());
            previous_separator = false;
        } else if matches!(ch, '-' | '_' | ' ') {
            if !previous_separator && !normalized.is_empty() {
                normalized.push('-');
                previous_separator = true;
            }
        } else {
            return None;
        }
    }
    while normalized.ends_with('-') {
        normalized.pop();
    }
    if normalized.is_empty() { None } else { Some(normalized) }
}

fn icon_name_candidates(name: &str) -> Vec<String> {
    let dashed = name.replace('_', "-");
    let underscored = name.replace('-', "_");
    let mut candidates = Vec::new();
    for candidate in [name.to_string(), dashed, underscored] {
        if !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    candidates
}

fn phosphor_weight_bucket(weight: Option<&serde_json::Value>) -> &'static str {
    let value = weight
        .and_then(|v| v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse::<i64>().ok())))
        .unwrap_or(400);
    match value {
        ..=200 => "thin",
        201..=350 => "light",
        351..=599 => "regular",
        _ => "bold",
    }
}

pub(crate) fn embedded_icon_svg_bytes(relative_path: &str) -> Option<&'static [u8]> {
    let svgs = super::named_icon_generated::NAMED_ICON_SVGS;
    svgs.binary_search_by_key(&relative_path, |(path, _)| *path).ok().map(|index| svgs[index].1)
}

pub(crate) fn named_icon_svg_bytes(
    family: &str,
    name: &str,
    weight: Option<&serde_json::Value>,
) -> Option<&'static [u8]> {
    let family = sanitize_icon_token(family)?;
    let name = sanitize_icon_token(name)?;

    for candidate in icon_name_candidates(&name) {
        let relative_path = format!("{family}/{candidate}.svg");
        if let Some(bytes) = embedded_icon_svg_bytes(&relative_path) {
            return Some(bytes);
        }
    }

    if family == "phosphor" {
        let bucket = phosphor_weight_bucket(weight);
        for candidate in icon_name_candidates(&name) {
            let filename = match bucket {
                "thin" => format!("{candidate}-thin.svg"),
                "light" => format!("{candidate}-light.svg"),
                "bold" => format!("{candidate}-bold.svg"),
                _ => format!("{candidate}.svg"),
            };
            let relative_path = format!("{family}/{bucket}/{filename}");
            if let Some(bytes) = embedded_icon_svg_bytes(&relative_path) {
                return Some(bytes);
            }
        }
    }
    None
}

fn named_icon_svg_text(
    family: &str,
    name: &str,
    weight: Option<&serde_json::Value>,
) -> Option<&'static str> {
    std::str::from_utf8(named_icon_svg_bytes(family, name, weight)?).ok()
}

pub fn canonical_named_icon_family(family: &str) -> Option<String> {
    sanitize_icon_token(family)
}

pub fn named_icon_family_label(family: &str) -> String {
    sanitize_icon_token(family)
        .unwrap_or_else(|| family.trim().to_ascii_lowercase())
        .split('-')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => {
                    first.to_ascii_uppercase().to_string() + &chars.as_str().to_ascii_lowercase()
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn svg_color_value(color: Color) -> String {
    let r = (color.r * 255.0).round().clamp(0.0, 255.0) as u8;
    let g = (color.g * 255.0).round().clamp(0.0, 255.0) as u8;
    let b = (color.b * 255.0).round().clamp(0.0, 255.0) as u8;
    if (color.a - 1.0).abs() <= f32::EPSILON {
        format!("#{r:02X}{g:02X}{b:02X}")
    } else {
        format!("rgba({r}, {g}, {b}, {:.3})", color.a.clamp(0.0, 1.0))
    }
}

fn colorize_icon_svg(svg_text: &str, color: Color) -> String {
    let color_value = svg_color_value(color);
    if let Some(index) = svg_text.find("<svg") {
        let insert_at = index + 4;
        let mut output = String::with_capacity(svg_text.len() + color_value.len() + 24);
        output.push_str(&svg_text[..insert_at]);
        output.push_str(&format!(r#" color="{color_value}""#));
        output.push_str(&svg_text[insert_at..]);
        output
    } else {
        svg_text.to_string()
    }
}

fn shared_empty_fontdb() -> Arc<resvg::usvg::fontdb::Database> {
    Arc::clone(EMPTY_FONTDB.get_or_init(|| Arc::new(resvg::usvg::fontdb::Database::new())))
}

#[cfg(test)]
pub(crate) fn shared_empty_fontdb_for_test() -> Arc<resvg::usvg::fontdb::Database> {
    shared_empty_fontdb()
}

#[cfg(test)]
pub(crate) fn named_icon_image_cache_len() -> usize {
    NAMED_ICON_IMAGES.lock().len()
}

fn rasterize_svg_to_image_handle(svg_data: &str) -> Option<image::Handle> {
    use resvg::usvg;
    use tiny_skia::Transform;

    let mut opt = usvg::Options::default();
    opt.fontdb = shared_empty_fontdb();

    let tree = usvg::Tree::from_str(svg_data, &opt).ok()?;
    let size = tree.size().to_int_size();
    let mut pixmap = tiny_skia::Pixmap::new(size.width(), size.height())?;
    let mut pm = pixmap.as_mut();
    resvg::render(&tree, Transform::default(), &mut pm);
    let png = pixmap.encode_png().ok()?;
    Some(image::Handle::from_bytes(png))
}

pub fn get_named_icon_image(family: &str, name: &str, color: Color) -> Option<image::Handle> {
    get_named_icon_image_with_weight(family, name, None, color)
}

pub fn get_named_icon_image_with_weight(
    family: &str,
    name: &str,
    weight: Option<&serde_json::Value>,
    color: Color,
) -> Option<image::Handle> {
    let family_key = sanitize_icon_token(family)?;
    let name_key = sanitize_icon_token(name)?;
    let weight_key = weight
        .and_then(|value| {
            value.as_i64().map(|v| v.to_string()).or_else(|| value.as_str().map(str::to_string))
        })
        .unwrap_or_else(|| "default".to_string());
    let cache_key = format!(
        "{family_key}/{name_key}/{weight_key}/{:.4}/{:.4}/{:.4}/{:.4}",
        color.r, color.g, color.b, color.a
    );
    if let Some(handle) = NAMED_ICON_IMAGES.lock().get(&cache_key).cloned() {
        return Some(handle);
    }

    let svg_text = named_icon_svg_text(&family_key, &name_key, weight)?;
    let handle = rasterize_svg_to_image_handle(&colorize_icon_svg(svg_text, color))?;
    NAMED_ICON_IMAGES.lock().insert(cache_key, handle.clone());
    Some(handle)
}

pub fn named_icon_catalog() -> &'static [NamedIconFamily] {
    NAMED_ICON_CATALOG.as_slice()
}

pub fn named_icon_family_json(family: &str) -> Option<&'static str> {
    let family = canonical_named_icon_family(family)?;
    let &(_, start, end) = super::named_icon_generated::NAMED_ICON_FAMILY_RANGES
        .iter()
        .find(|(name, _, _)| *name == family.as_str())?;
    super::named_icon_generated::NAMED_ICON_CATALOG_JSON.get(start..end)
}
#[cfg(test)]
#[path = "named_icons_tests.rs"]
mod named_icons_tests;
