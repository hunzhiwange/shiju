use super::*;

#[test]
fn noop_name() {
    let p = NoopEmbedding;
    assert_eq!(p.name(), "none");
    assert_eq!(p.dimensions(), 0);
}

#[tokio::test]
async fn noop_embed_returns_empty() {
    let p = NoopEmbedding;
    let result = p.embed(&["hello"]).await.unwrap();
    assert!(result.is_empty());
}

#[tokio::test]
async fn noop_embed_one_returns_error() {
    let p = NoopEmbedding;
    let result = p.embed_one("hello").await;
    assert!(result.is_err());
}

#[tokio::test]
async fn noop_embed_empty_batch() {
    let p = NoopEmbedding;
    let result = p.embed(&[]).await.unwrap();
    assert!(result.is_empty());
}

#[tokio::test]
async fn noop_embed_multiple_texts() {
    let p = NoopEmbedding;
    let result = p.embed(&["a", "b", "c"]).await.unwrap();
    assert!(result.is_empty());
}
