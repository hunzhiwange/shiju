use iced::advanced::text::highlighter::Highlighter;

use super::input_mention_highlighter::{
    Highlight, MentionHighlighter, Settings, mention_display_format, mention_format,
    mention_hidden_format,
};

#[test]
fn highlighter_finds_mentions_with_supported_characters() {
    let mut highlighter = MentionHighlighter::new(&Settings::default());
    let ranges: Vec<_> =
        highlighter.highlight_line("hello @user/work.space-1:#tag and @second\\path!").collect();

    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[0].0, 6..29);
    assert!(ranges[0].1.is_mention);
    assert_eq!(ranges[1].0, 34..46);
    assert_eq!(highlighter.current_line(), 1);
}

#[test]
fn highlighter_accepts_every_supported_single_byte_character() {
    let mut highlighter = MentionHighlighter::new(&Settings::default());
    let ranges: Vec<_> = highlighter.highlight_line("@azAZ09/\\._-:#").collect();

    assert_eq!(ranges.len(), 1);
    assert_eq!(ranges[0].0, 0..14);
    assert!(ranges[0].1.is_mention);
}

#[test]
fn highlighter_ignores_bare_at_and_stops_on_invalid_characters() {
    let mut highlighter = MentionHighlighter::new(&Settings::default());
    let ranges: Vec<_> = highlighter.highlight_line("@ @ok, email a@b.com").collect();

    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[0].0, 2..5);
    assert_eq!(ranges[1].0, 14..20);
}

#[test]
fn highlighter_handles_adjacent_mentions_and_unicode_paths() {
    let mut highlighter = MentionHighlighter::new(&Settings::default());
    let ranges: Vec<_> = highlighter.highlight_line("@one@two @ascii中 @").collect();

    assert_eq!(ranges.len(), 3);
    assert_eq!(ranges[0].0, 0..4);
    assert_eq!(ranges[1].0, 4..8);
    assert_eq!(ranges[2].0, 9..18);
    assert!(ranges.iter().all(|(_, highlight)| highlight.is_mention));
    assert_eq!(highlighter.current_line(), 1);
}

#[test]
fn highlighter_returns_empty_ranges_without_complete_mentions() {
    let mut highlighter = MentionHighlighter::new(&Settings::default());

    for line in ["", "plain text", "@", "end @", "emoji 中"] {
        let ranges: Vec<_> = highlighter.highlight_line(line).collect();
        assert!(ranges.is_empty(), "{line:?}");
    }

    assert_eq!(highlighter.current_line(), 5);
}

#[test]
fn line_tracking_can_change_update_and_saturate() {
    let mut highlighter = MentionHighlighter::new(&Settings::default());
    highlighter.change_line(41);
    assert_eq!(highlighter.current_line(), 41);

    highlighter.update(&Settings::default());
    assert_eq!(highlighter.current_line(), 0);

    highlighter.change_line(usize::MAX);
    let _: Vec<_> = highlighter.highlight_line("@max").collect();
    assert_eq!(highlighter.current_line(), usize::MAX);
}

#[test]
fn mention_formats_choose_visible_hidden_or_default_colors() {
    let theme = iced::Theme::Light;
    let mention = Highlight { is_mention: true };
    let plain = Highlight { is_mention: false };

    let visible_mention = mention_format(&mention, &theme);
    assert_eq!(visible_mention.color, Some(theme.palette().primary));
    assert_eq!(visible_mention.font, None);

    let visible_plain = mention_format(&plain, &theme);
    assert_eq!(visible_plain.color, None);
    assert_eq!(visible_plain.font, None);

    let hidden_mention = mention_hidden_format(&mention, &theme);
    assert_eq!(hidden_mention.color, Some(iced::Color::TRANSPARENT));
    assert_eq!(hidden_mention.font, None);

    let hidden_plain = mention_hidden_format(&plain, &theme);
    assert_eq!(hidden_plain.color, None);
    assert_eq!(hidden_plain.font, None);

    assert_eq!(mention_display_format(true)(&mention, &theme).color, Some(theme.palette().primary));
    assert_eq!(
        mention_display_format(false)(&mention, &theme).color,
        Some(iced::Color::TRANSPARENT)
    );
}

#[test]
fn highlighter_preserves_utf8_ranges_for_chinese_and_quoted_paths() {
    let line =
        r#"看 @原始视频.mov @"已粘贴 2026-11-03 下午3.06.58.textClipping" @目录/副本.mov:10"#;
    let mut highlighter = MentionHighlighter::new(&Settings::default());
    let mentions =
        highlighter.highlight_line(line).map(|(range, _)| &line[range]).collect::<Vec<_>>();
    assert_eq!(
        mentions,
        vec![
            "@原始视频.mov",
            r#"@"已粘贴 2026-11-03 下午3.06.58.textClipping""#,
            "@目录/副本.mov:10"
        ]
    );
}

#[test]
fn inline_highlights_cover_full_labels_without_changing_raw_mentions() {
    let label = "Create Task Plans · ACP";
    let line = format!("看 {label} @src/lib.rs");
    let start = "看 ".len();
    let settings =
        Settings { inline: std::rc::Rc::new(vec![vec![], vec![start..start + label.len()]]) };
    let mut highlighter = MentionHighlighter::new(&settings);
    assert_eq!(highlighter.highlight_line("first").count(), 0);
    let labels = highlighter.highlight_line(&line).map(|(r, _)| &line[r]).collect::<Vec<_>>();
    assert_eq!(labels, [label, "@src/lib.rs"]);
    assert_eq!(settings, settings.clone());
    assert_ne!(settings, Settings { inline: std::rc::Rc::new((*settings.inline).clone()) });
}
