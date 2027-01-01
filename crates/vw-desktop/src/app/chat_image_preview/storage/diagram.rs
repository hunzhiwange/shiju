use super::{
    MAX_IMAGE_EDGE, MAX_PIXEL_BYTES, SIZE_ERROR, WRITE_ERROR, write_atomic, write_background,
};
use desktop_ui_controls::mermaid::{Export, ExportFormat};
use resvg::{tiny_skia, usvg};
use std::{io::Write, path::PathBuf};

pub(crate) async fn export_diagram(export: Export) -> Result<Option<PathBuf>, &'static str> {
    let extension = match export.format {
        ExportFormat::Svg => "svg",
        ExportFormat::Png => "png",
    };
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_file_name(format!("mermaid.{extension}"))
        .add_filter(extension.to_ascii_uppercase(), &[extension])
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let mut path = file.path().to_owned();
    // Never replace a different file than the one confirmed in the dialog.
    let append_extension = path.extension().is_none();
    if append_extension {
        path.set_extension(extension);
    } else if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case(extension)) {
        return Err("格式不匹配");
    }
    write_background(move || {
        let bytes = encode(export)?;
        if append_extension {
            let mut temp = tempfile::NamedTempFile::new_in(path.parent().ok_or(WRITE_ERROR)?)
                .map_err(|_| WRITE_ERROR)?;
            temp.write_all(&bytes).map_err(|_| WRITE_ERROR)?;
            temp.persist_noclobber(&path).map_err(|_| WRITE_ERROR)?;
        } else {
            write_atomic(&path, None, |writer| writer.write_all(&bytes).map_err(|_| WRITE_ERROR))?;
        }
        Ok(Some(path))
    })
    .await
}

fn encode(export: Export) -> Result<Vec<u8>, &'static str> {
    let iced::advanced::svg::Data::Bytes(bytes) = export.handle.data() else {
        return Err(WRITE_ERROR);
    };
    // The preview gets its background from the chat bubble. Keep light labels
    // legible when the standalone file is opened on a white page.
    let mut svg = std::str::from_utf8(bytes).map_err(|_| WRITE_ERROR)?.to_owned();
    let start = svg.strip_prefix("<svg ").and_then(|_| svg.find('>')).ok_or(WRITE_ERROR)?;
    let color = if export.dark { "#2b2b2b" } else { "#ffffff" };
    svg.insert_str(start + 1, &format!(r#"<rect width="100%" height="100%" fill="{color}"/>"#));
    match export.format {
        ExportFormat::Svg => Ok(svg.into_bytes()),
        ExportFormat::Png => rasterize(&svg),
    }
}

fn rasterize(svg: &str) -> Result<Vec<u8>, &'static str> {
    let mut options = usvg::Options::default();
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    options.image_href_resolver.resolve_data = Box::new(|_, _, _| None);
    options.fontdb_mut().load_system_fonts();
    let tree = usvg::Tree::from_str(svg, &options).map_err(|_| WRITE_ERROR)?;
    let size = tree.size();
    let scale = 2.0_f32.min(MAX_IMAGE_EDGE as f32 / size.width().max(size.height()));
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;
    if u64::from(width) * u64::from(height) * 4 > MAX_PIXEL_BYTES {
        return Err(SIZE_ERROR);
    }
    let mut pixmap = tiny_skia::Pixmap::new(width, height).ok_or(SIZE_ERROR)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    pixmap.encode_png().map_err(|_| WRITE_ERROR)
}

#[cfg(test)]
#[path = "diagram_tests.rs"]
mod tests;
