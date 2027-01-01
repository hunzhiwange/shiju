use super::*;

#[test]
fn exported_diagrams_keep_the_preview_palette_and_vector_text() {
    for (dark, color) in [(true, "#2b2b2b"), (false, "#ffffff")] {
        let (_, handle) = desktop_ui_controls::mermaid::preview_with_handle::<()>(
            Some("mermaid"),
            "flowchart TD\n A[开始] --> B[完成]",
            dark,
        )
        .unwrap();
        let svg =
            String::from_utf8(encode(Export { handle, dark, format: ExportFormat::Svg }).unwrap())
                .unwrap();
        assert!(svg.contains(color));
        assert!(svg.contains("开始"));
        assert!(svg.contains("<text"));
    }
}

#[test]
fn png_export_renders_at_double_size_and_limits_long_edges() {
    for (width, expected) in [(40, 80), (8192, MAX_IMAGE_EDGE)] {
        let svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="10"><rect width="100%" height="100%" fill="red"/></svg>"#
        );
        let handle = iced::widget::svg::Handle::from_memory(svg.into_bytes());
        let png = encode(Export { handle, dark: false, format: ExportFormat::Png }).unwrap();
        let bitmap =
            image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap().to_rgba8();
        assert_eq!(bitmap.width(), expected);
        assert_eq!(bitmap.get_pixel(0, 0).0, [255, 0, 0, 255]);
    }
}
