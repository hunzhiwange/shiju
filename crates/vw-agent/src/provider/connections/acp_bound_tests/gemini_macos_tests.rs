use super::*;
use serde_json::json;

#[test]
fn gemini_macos_exchange_checks_signature_distinct_ids_and_media_bytes() {
    let exchange: ToolExchange = serde_json::from_value(json!({
        "text_call_id": "read-text",
        "image_call_id": "read-image",
        "signature": "fixture-signature",
        "text_marker": "TEXT_MARKER",
        "image_data": "AAAA"
    }))
    .unwrap();
    let inline = json!({"inlineData":{"mimeType":"image/png","data":"AAAA"}});
    let mut request = json!({"contents":[
        {"role":"user","parts":[{"text":"Read both files"}]},
        {"role":"model","parts":[
            {"functionCall":{"id":"read-text","name":"read_file"},"thoughtSignature":"fixture-signature"},
            {"functionCall":{"id":"read-image","name":"read_file"}}
        ]},
        {"role":"user","parts":[
            {"functionResponse":{"id":"read-text","name":"read_file","response":{"output":"TEXT_MARKER"}}},
            {"functionResponse":{"id":"read-image","name":"read_file","response":{},"parts":[inline.clone()]}}
        ]}
    ]});
    assert!(exchange.is_valid());
    assert!(exchange.matches(&request));

    let parts = request["contents"][2]["parts"].as_array_mut().unwrap();
    parts[1]["functionResponse"].as_object_mut().unwrap().remove("parts");
    parts.push(inline);
    assert!(exchange.matches(&request));

    for (pointer, replacement) in [
        ("/contents/1/parts/0/thoughtSignature", json!(null)),
        ("/contents/1/parts/1/functionCall/id", json!("read-text")),
        ("/contents/2/parts/1/functionResponse/id", json!("read-text")),
        ("/contents/2/parts/2/inlineData/data", json!("BBBB")),
    ] {
        let mut changed = request.clone();
        *changed.pointer_mut(pointer).unwrap() = replacement;
        assert!(!exchange.matches(&changed), "{pointer}");
    }
}
