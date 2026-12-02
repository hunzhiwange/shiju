//! 测试供应商 API 密钥的读写门面。

use super::{ApiInfo, Info};

#[test]
fn auth_store_facade_sets_gets_lists_and_removes_unique_provider() {
    let provider = format!("vw-agent-auth-test-{}", std::process::id());
    let previous = super::get(&provider);
    let info = Info::Api(ApiInfo { key: "test-key".to_string() });

    let result = (|| {
        super::set(&provider, &info)?;
        match super::get(&provider) {
            Some(Info::Api(api)) => assert_eq!(api.key, "test-key"),
            other => panic!("expected api auth info, got {other:?}"),
        }
        assert!(super::all().contains_key(&provider));
        super::remove(&provider)?;
        assert!(super::get(&provider).is_none());
        Ok::<(), std::io::Error>(())
    })();

    if let Some(previous) = previous {
        let _ = super::set(&provider, &previous);
    }

    result.expect("auth store facade should read and write through global path");
}
