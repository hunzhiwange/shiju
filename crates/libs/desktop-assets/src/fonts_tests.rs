use std::borrow::Cow;

#[test]
fn load_all_returns_borrowed_fonts_in_registration_order() {
    #[cfg(target_os = "macos")]
    let expected = [super::JETBRAINS_MONO_REGULAR, super::JETBRAINS_MONO_BOLD];

    #[cfg(not(target_os = "macos"))]
    let expected = [
        super::JETBRAINS_MONO_REGULAR,
        super::JETBRAINS_MONO_BOLD,
        super::NOTO_SANS_CJK_SC_REGULAR,
        super::NOTO_SANS_CJK_SC_BOLD,
    ];

    let fonts = super::load_all();

    assert_eq!(fonts.len(), expected.len());
    for (font, expected_bytes) in fonts.into_iter().zip(expected) {
        let Cow::Borrowed(actual_bytes) = font else {
            panic!("embedded fonts must remain borrowed");
        };
        assert_eq!(actual_bytes, expected_bytes);
    }
}

#[test]
fn embedded_font_assets_have_expected_sfnt_signatures() {
    let fonts = [
        ("JetBrains Mono Regular", super::JETBRAINS_MONO_REGULAR, b"\0\x01\0\0".as_slice()),
        ("JetBrains Mono Bold", super::JETBRAINS_MONO_BOLD, b"\0\x01\0\0".as_slice()),
        ("Noto Sans CJK SC Regular", super::NOTO_SANS_CJK_SC_REGULAR, b"OTTO".as_slice()),
        ("Noto Sans CJK SC Bold", super::NOTO_SANS_CJK_SC_BOLD, b"OTTO".as_slice()),
    ];

    for (name, bytes, signature) in fonts {
        assert!(bytes.len() > signature.len(), "{name} must contain font data");
        assert_eq!(&bytes[..signature.len()], signature, "unexpected signature for {name}");
    }
}

#[test]
fn regular_and_bold_font_assets_are_distinct() {
    assert!(
        super::JETBRAINS_MONO_REGULAR != super::JETBRAINS_MONO_BOLD,
        "JetBrains Mono weights must use distinct assets"
    );
    assert!(
        super::NOTO_SANS_CJK_SC_REGULAR != super::NOTO_SANS_CJK_SC_BOLD,
        "Noto Sans CJK SC weights must use distinct assets"
    );
}

#[test]
fn embedded_cjk_font_shapes_and_rasterizes_mixed_ui_text() {
    use iced::advanced::graphics::text::cosmic_text::{
        Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight,
    };

    let mut db = iced::advanced::graphics::text::cosmic_text::fontdb::Database::new();
    db.load_font_data(super::NOTO_SANS_CJK_SC_REGULAR.to_vec());
    db.load_font_data(super::NOTO_SANS_CJK_SC_BOLD.to_vec());
    let mut system = FontSystem::new_with_locale_and_db("zh-CN".into(), db);
    let mut cache = SwashCache::new();
    for weight in [Weight::NORMAL, Weight::BOLD] {
        let mut buffer = Buffer::new(&mut system, Metrics::new(16.0, 24.0));
        buffer.set_size(&mut system, Some(800.0), Some(200.0));
        buffer.set_text(
            &mut system,
            "识矩：选择文件夹开始一个项目，最近项目 shiju /Users/test",
            &Attrs::new().family(Family::Name("Noto Sans CJK SC")).weight(weight),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut system, false);
        let mut count = 0;
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                assert_ne!(glyph.glyph_id, 0, "UI text must not use a missing glyph");
                let key = glyph.physical((0.0, 0.0), 1.0).cache_key;
                assert!(cache.get_image(&mut system, key).is_some());
                count += 1;
            }
        }
        assert!(count > 20, "mixed UI text must produce shaped glyphs");
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_ui_font_rasterizes_chinese_in_mixed_text() {
    use iced::advanced::graphics::text::{
        cosmic_text::{Attrs, Buffer, Family, Metrics, Shaping, Style, SwashCache, Weight},
        font_system,
    };

    super::configure_ui_fonts();
    let mut system = font_system().write().unwrap();
    let fonts = system.raw();
    let attrs = Attrs::new().family(Family::Name(super::ui_font_name()));
    let mut cache = SwashCache::new();
    let text = "A1中文「」";
    for style in [Style::Normal, Style::Italic] {
        for weight in [Weight::NORMAL, Weight::MEDIUM, Weight::BOLD] {
            let mut buffer = Buffer::new(fonts, Metrics::new(16.0, 24.0));
            buffer.set_text(
                fonts,
                text,
                &attrs.clone().style(style).weight(weight),
                Shaping::Advanced,
                None,
            );
            let mut glyph_count = 0;
            for glyph in buffer.layout_runs().flat_map(|run| run.glyphs) {
                glyph_count += 1;
                let source = &text[glyph.start..glyph.end];
                assert_ne!(glyph.glyph_id, 0, "missing glyph for {source:?}");
                let key = glyph.physical((0.0, 0.0), 1.0).cache_key;
                assert!(
                    cache
                        .get_image(fonts, key)
                        .as_ref()
                        .is_some_and(|image| { image.data.iter().any(|&value| value != 0) }),
                    "no visible pixels for {source:?} at {style:?} {weight:?}"
                );
            }
            assert_eq!(glyph_count, text.chars().count());
        }
    }
}

#[cfg(target_os = "macos")]
#[test]
fn macos_configure_ui_fonts_and_load_all_do_not_duplicate_cjk_fonts() {
    use iced::advanced::graphics::text::{cosmic_text::fontdb::Database, font_system};

    super::configure_ui_fonts();
    let count_cjk_faces = || {
        let mut fonts = font_system().write().expect("write font system");
        fonts
            .raw()
            .db()
            .faces()
            .filter(|face| face.families.iter().any(|(name, _)| name == super::BUNDLED_UI_FONT))
            .count()
    };

    let cjk_faces_first = count_cjk_faces();
    assert!(cjk_faces_first >= 2, "configure_ui_fonts must register bundled CJK faces on macOS");

    // Repeated configuration calls must remain idempotent.
    super::configure_ui_fonts();
    assert_eq!(count_cjk_faces(), cjk_faces_first);

    let loaded = super::load_all();
    assert_eq!(loaded.len(), 2);
    assert!(
        !loaded.iter().any(|font| font.as_ref() == super::NOTO_SANS_CJK_SC_REGULAR),
        "load_all must not re-include NOTO_SANS_CJK_SC_REGULAR on macOS"
    );
    assert!(
        !loaded.iter().any(|font| font.as_ref() == super::NOTO_SANS_CJK_SC_BOLD),
        "load_all must not re-include NOTO_SANS_CJK_SC_BOLD on macOS"
    );

    let mut fresh_db = Database::new();
    for font in loaded {
        fresh_db.load_font_data(font.into_owned());
    }
    assert!(
        fresh_db.faces().any(|face| face.families.iter().any(|(name, _)| name == "JetBrains Mono")),
        "load_all must still provide JetBrains Mono faces on macOS"
    );
    assert!(
        !fresh_db
            .faces()
            .any(|face| face.families.iter().any(|(name, _)| name == super::BUNDLED_UI_FONT)),
        "load_all must not load Noto Sans CJK SC faces on macOS"
    );
}
