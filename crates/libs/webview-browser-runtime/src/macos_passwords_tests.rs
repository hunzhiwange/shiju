use super::*;

#[test]
fn sealed_login_requires_the_original_user_site_and_key() {
    let key = XChaCha20Poly1305::new(&XChaCha20Poly1305::generate_key(&mut OsRng));
    let binding = b"user-1|https://example.com";
    let value = b"example login";
    let bytes = seal(&key, binding, value).unwrap();
    assert_ne!(bytes, seal(&key, binding, value).unwrap());
    assert_eq!(unseal(&key, binding, &json!(bytes)).unwrap().as_bytes(), value);
    assert!(unseal(&key, b"user-2|https://example.com", &json!(bytes)).is_none());
    assert!(unseal(&key, b"user-1|https://other.example", &json!(bytes)).is_none());
    let other = XChaCha20Poly1305::new(&XChaCha20Poly1305::generate_key(&mut OsRng));
    assert!(unseal(&other, binding, &json!(bytes)).is_none());
    let mut damaged = bytes;
    damaged[24] ^= 1;
    assert!(unseal(&key, binding, &json!(damaged)).is_none());
    assert!(unseal(&key, binding, &json!([0])).is_none());
}
