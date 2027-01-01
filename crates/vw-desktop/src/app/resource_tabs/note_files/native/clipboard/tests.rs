use super::*;

#[test]
fn mixed_copy_escapes_text_and_embeds_only_selected_images_in_order() {
    let first = "一<&\n";
    let label = "插图.png";
    let middle = "\n二\n";
    let second = first.len() + label.len() + middle.len();
    let selected = SelectedContent {
        text: format!("{first}{label}{middle}{label}\n尾"),
        images: vec![
            (first.len()..first.len() + label.len(), "first".into()),
            (second..second + label.len(), "second".into()),
        ],
    };
    let data = HashMap::from([
        ("first".into(), b"\x89PNG\r\n\x1a\n".to_vec()),
        ("second".into(), b"GIF89a".to_vec()),
    ]);
    let html = rich_text(&selected, &data).unwrap();
    assert_eq!(plain_text(&selected).unwrap(), "一<&\n\n二\n\n尾");
    assert!(html.contains("一&lt;&amp;<br>"));
    assert!(html.contains("<br>二<br>"));
    assert!(html.contains("<br>尾"));
    assert_eq!(html.matches("alt=\"插图.png\"").count(), 2);
    assert!(
        html.find("data:image/png;base64,").unwrap() < html.find("data:image/gif;base64,").unwrap()
    );
    assert!(rich_text(&selected, &HashMap::new()).is_err());
}

#[test]
fn mixed_copy_rejects_non_image_data() {
    let selected =
        SelectedContent { text: "title\na.png".into(), images: vec![(6..11, "id".into())] };
    let data = HashMap::from([("id".into(), b"<script>".to_vec())]);
    assert!(rich_text(&selected, &data).is_err());
}
