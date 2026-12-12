use super::*;

#[test]
fn empty_text() {
    assert!(chunk_markdown("", 512).is_empty());
    assert!(chunk_markdown("   ", 512).is_empty());
}

#[test]
fn single_short_paragraph() {
    let chunks = chunk_markdown("Hello world", 512);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].content, "Hello world");
    assert!(chunks[0].heading.is_none());
}

#[test]
fn heading_sections() {
    let text = "# Title\nSome intro.\n\n## Section A\nContent A.\n\n## Section B\nContent B.";
    let chunks = chunk_markdown(text, 512);
    assert!(chunks.len() >= 3);
    assert!(chunks[0].heading.is_none() || chunks[0].heading.as_deref() == Some("# Title"));
}

#[test]
fn respects_max_tokens() {
    let long_text: String = (0..200).fold(String::new(), |mut s, i| {
        use std::fmt::Write;
        let _ = writeln!(s, "This is sentence number {i} with some extra words to fill it up.");
        s
    });
    let chunks = chunk_markdown(&long_text, 50);
    assert!(chunks.len() > 1, "Expected multiple chunks, got {}", chunks.len());
    for chunk in &chunks {
        assert!(chunk.content.len() <= 300, "Chunk too long: {} chars", chunk.content.len());
    }
}

#[test]
fn preserves_heading_in_split_sections() {
    let mut text = String::from("## Big Section\n");
    for i in 0..100 {
        use std::fmt::Write;
        let _ = write!(text, "Line {i} with some content here.\n\n");
    }
    let chunks = chunk_markdown(&text, 50);
    assert!(chunks.len() > 1);
    for chunk in &chunks {
        if chunk.heading.is_some() {
            assert_eq!(chunk.heading.as_deref(), Some("## Big Section"));
        }
    }
}

#[test]
fn indexes_are_sequential() {
    let text = "# A\nContent A\n\n# B\nContent B\n\n# C\nContent C";
    let chunks = chunk_markdown(text, 512);
    for (i, chunk) in chunks.iter().enumerate() {
        assert_eq!(chunk.index, i);
    }
}

#[test]
fn chunk_count_reasonable() {
    let text = "Hello world. This is a test document.";
    let chunks = chunk_markdown(text, 512);
    assert_eq!(chunks.len(), 1);
}

#[test]
fn headings_only_no_body() {
    let text = "# Title\n## Section A\n## Section B\n### Subsection";
    let chunks = chunk_markdown(text, 512);
    assert!(!chunks.is_empty());
}

#[test]
fn deeply_nested_headings_ignored() {
    let text = "# Top\nIntro\n#### Deep heading\nDeep content";
    let chunks = chunk_markdown(text, 512);
    assert!(!chunks.is_empty());
    let all_content: String = chunks.iter().map(|c| c.content.clone()).collect();
    assert!(all_content.contains("Deep heading"));
    assert!(all_content.contains("Deep content"));
}

#[test]
fn very_long_single_line_no_newlines() {
    let text = "word ".repeat(5000);
    let chunks = chunk_markdown(&text, 50);
    assert!(!chunks.is_empty());
}

#[test]
fn only_newlines_and_whitespace() {
    assert!(chunk_markdown("\n\n\n   \n\n", 512).is_empty());
}

#[test]
fn max_tokens_zero() {
    let chunks = chunk_markdown("Hello world", 0);
    assert!(!chunks.is_empty());
}

#[test]
fn max_tokens_one() {
    let text = "Line one\nLine two\nLine three";
    let chunks = chunk_markdown(text, 1);
    assert!(!chunks.is_empty());
}

#[test]
fn unicode_content() {
    let text = "# 日本語\nこんにちは世界\n\n## Émojis\n🦀 Rust is great";
    let chunks = chunk_markdown(text, 512);
    assert!(!chunks.is_empty());
    let all: String = chunks.iter().map(|c| c.content.clone()).collect();
    assert!(all.contains("こんにちは"));
    assert!(all.contains("🦀"));
}

#[test]
fn fts5_special_chars_in_content() {
    let text = "Content with \"quotes\" and (parentheses) and * asterisks *";
    let chunks = chunk_markdown(text, 512);
    assert_eq!(chunks.len(), 1);
    assert!(chunks[0].content.contains("\"quotes\""));
}

#[test]
fn multiple_blank_lines_between_paragraphs() {
    let text = "Paragraph one.\n\n\n\n\nParagraph two.\n\n\n\nParagraph three.";
    let chunks = chunk_markdown(text, 512);
    assert_eq!(chunks.len(), 1);
    assert!(chunks[0].content.contains("Paragraph one"));
    assert!(chunks[0].content.contains("Paragraph three"));
}

#[test]
fn heading_at_end_of_text() {
    let text = "Some content\n# Trailing Heading";
    let chunks = chunk_markdown(text, 512);
    assert!(!chunks.is_empty());
}

#[test]
fn single_heading_no_content() {
    let text = "# Just a heading";
    let chunks = chunk_markdown(text, 512);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].heading.as_deref(), Some("# Just a heading"));
}

#[test]
fn no_content_loss() {
    let text = "# A\nContent A line 1\nContent A line 2\n\n## B\nContent B\n\n## C\nContent C";
    let chunks = chunk_markdown(text, 512);
    let reassembled: String = chunks.iter().fold(String::new(), |mut s, c| {
        use std::fmt::Write;
        let _ = writeln!(s, "{}", c.content);
        s
    });
    for word in ["Content", "line", "1", "2"] {
        assert!(reassembled.contains(word), "Missing word '{word}' in reassembled chunks");
    }
}

#[test]
fn split_on_headings_keeps_preamble_and_recognized_heading_levels() {
    let sections = split_on_headings("Preamble\n# One\nA\n## Two\nB\n### Three\nC\n#### Four\nD");

    assert_eq!(sections.len(), 4);
    assert_eq!(sections[0], (None, "Preamble\n".to_string()));
    assert_eq!(sections[1], (Some("# One".to_string()), "A\n".to_string()));
    assert_eq!(sections[2], (Some("## Two".to_string()), "B\n".to_string()));
    assert_eq!(sections[3], (Some("### Three".to_string()), "C\n#### Four\nD\n".to_string()));
}

#[test]
fn split_on_headings_preserves_empty_heading_sections() {
    let sections = split_on_headings("# A\n## B\nBody");

    assert_eq!(sections.len(), 2);
    assert_eq!(sections[0], (Some("# A".to_string()), String::new()));
    assert_eq!(sections[1], (Some("## B".to_string()), "Body\n".to_string()));
}

#[test]
fn split_on_blank_lines_collapses_whitespace_separators() {
    let paragraphs = split_on_blank_lines("one\n two\n\n   \nthree\n\nfour");

    assert_eq!(
        paragraphs,
        vec!["one\n two\n".to_string(), "three\n".to_string(), "four\n".to_string()]
    );
}

#[test]
fn split_on_blank_lines_ignores_empty_input() {
    assert!(split_on_blank_lines("").is_empty());
    assert!(split_on_blank_lines("\n \n\t\n").is_empty());
}

#[test]
fn split_on_lines_batches_until_limit_and_keeps_oversized_lines() {
    let chunks = split_on_lines("aa\nbb\nlonggggggg\nc\n", 8);

    assert_eq!(chunks, vec!["aa\nbb\n".to_string(), "longgggggg\n".to_string(), "c\n".to_string()]);
}

#[test]
fn split_on_lines_zero_limit_still_returns_lines() {
    assert_eq!(
        split_on_lines("first\nsecond", 0),
        vec!["first\n".to_string(), "second\n".to_string()]
    );
}

#[test]
fn chunk_markdown_reindexes_after_filtering_empty_line_chunks() {
    let chunks = chunk_markdown("# Title\n\n\nbody\n\n\n", 1);

    assert!(!chunks.is_empty());
    for (index, chunk) in chunks.iter().enumerate() {
        assert_eq!(chunk.index, index);
        assert!(!chunk.content.trim().is_empty());
    }
}

#[test]
fn chunk_markdown_splits_oversized_heading_section_before_line_chunks() {
    let chunks = chunk_markdown("## Oversized\nalpha\nbeta\ngamma\n", 2);

    assert!(chunks.len() > 2);
    assert_eq!(chunks[0].content, "## Oversized");
    assert_eq!(chunks[1].content, "## Oversized");
    assert!(chunks.iter().any(|chunk| chunk.content == "alpha"));
    assert!(chunks.iter().any(|chunk| chunk.content == "beta"));
    assert!(chunks.iter().any(|chunk| chunk.content == "gamma"));
    for (index, chunk) in chunks.iter().enumerate() {
        assert_eq!(chunk.index, index);
        assert_eq!(chunk.heading.as_deref(), Some("## Oversized"));
    }
}
