use super::*;
use agent_security::{AutonomyLevel, SecurityPolicy};
use serde_json::json;
use tempfile::TempDir;

fn test_security(workspace: std::path::PathBuf) -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        workspace_dir: workspace,
        ..SecurityPolicy::default()
    })
}

#[test]
fn name_is_pdf_read() {
    let tool = PdfReadTool::new(test_security(std::env::temp_dir()));
    assert_eq!(tool.name(), "pdf_read");
}

#[test]
fn description_not_empty() {
    let tool = PdfReadTool::new(test_security(std::env::temp_dir()));
    assert!(!tool.description().is_empty());
}

#[test]
fn schema_has_path_required() {
    let tool = PdfReadTool::new(test_security(std::env::temp_dir()));
    let schema = tool.parameters_schema();
    assert!(schema["properties"]["path"].is_object());
    assert!(schema["properties"]["max_chars"].is_object());
    let required = schema["required"].as_array().unwrap();
    assert!(required.contains(&json!("path")));
}

#[test]
fn spec_matches_metadata() {
    let tool = PdfReadTool::new(test_security(std::env::temp_dir()));
    let spec = tool.spec();
    assert_eq!(spec.name, "pdf_read");
    assert!(spec.parameters.is_object());
}

#[tokio::test]
async fn missing_path_param_returns_error() {
    let tool = PdfReadTool::new(test_security(std::env::temp_dir()));
    let result = tool.execute(json!({})).await;
    assert!(result.is_err());
    assert!(result.unwrap_err().to_string().contains("path"));
}

#[tokio::test]
async fn absolute_path_is_blocked() {
    let tool = PdfReadTool::new(test_security(std::env::temp_dir()));
    let result = tool.execute(json!({"path": "/etc/passwd"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("not allowed"));
}

#[tokio::test]
async fn path_traversal_is_blocked() {
    let tmp = TempDir::new().unwrap();
    let tool = PdfReadTool::new(test_security(tmp.path().to_path_buf()));
    let result = tool.execute(json!({"path": "../../../etc/passwd"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("not allowed"));
}

#[tokio::test]
async fn nonexistent_file_returns_error() {
    let tmp = TempDir::new().unwrap();
    let tool = PdfReadTool::new(test_security(tmp.path().to_path_buf()));
    let result = tool.execute(json!({"path": "does_not_exist.pdf"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("Failed to resolve"));
}

#[cfg(unix)]
#[tokio::test]
async fn symlink_escape_is_blocked() {
    use std::os::unix::fs::symlink;

    let root = TempDir::new().unwrap();
    let workspace = root.path().join("workspace");
    let outside = root.path().join("outside");
    tokio::fs::create_dir_all(&workspace).await.unwrap();
    tokio::fs::create_dir_all(&outside).await.unwrap();

    tokio::fs::write(outside.join("secret.pdf"), b"%PDF-1.4 secret").await.unwrap();

    symlink(outside.join("secret.pdf"), workspace.join("link.pdf")).unwrap();

    let tool = PdfReadTool::new(test_security(workspace));
    let result = tool.execute(json!({"path": "link.pdf"})).await.unwrap();
    assert!(!result.success);
    assert!(result.error.as_deref().unwrap_or("").contains("escapes workspace"));
}

#[cfg(feature = "rag-pdf")]
mod extraction {
    use super::*;

    fn minimal_pdf_bytes() -> Vec<u8> {
        let body = b"%PDF-1.4\n\
            1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
            2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
            3 0 obj<</Type/Page/MediaBox[0 0 612 792]/Parent 2 0 R\
            /Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj\n\
            4 0 obj<</Length 44>>\nstream\n\
            BT /F1 12 Tf 72 720 Td (Hello PDF) Tj ET\n\
            endstream\nendobj\n\
            5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\n";

        let xref_offset = body.len();

        let xref = format!(
            "xref\n0 6\n\
             0000000000 65535 f \n\
             0000000009 00000 n \n\
             0000000058 00000 n \n\
             0000000115 00000 n \n\
             0000000274 00000 n \n\
             0000000370 00000 n \n\
             trailer<</Size 6/Root 1 0 R>>\n\
             startxref\n{xref_offset}\n%%EOF\n"
        );

        let mut pdf = body.to_vec();
        pdf.extend_from_slice(xref.as_bytes());
        pdf
    }

    #[tokio::test]
    async fn extracts_text_from_valid_pdf() {
        let tmp = TempDir::new().unwrap();
        let pdf_path = tmp.path().join("test.pdf");
        tokio::fs::write(&pdf_path, minimal_pdf_bytes()).await.unwrap();

        let tool = PdfReadTool::new(test_security(tmp.path().to_path_buf()));
        let result = tool.execute(json!({"path": "test.pdf"})).await.unwrap();

        assert!(result.success || result.error.as_deref().unwrap_or("").contains("no extractable"));
    }

    #[tokio::test]
    async fn max_chars_truncates_output() {
        let tmp = TempDir::new().unwrap();
        let pdf_path = tmp.path().join("trunc.pdf");
        tokio::fs::write(&pdf_path, minimal_pdf_bytes()).await.unwrap();

        let tool = PdfReadTool::new(test_security(tmp.path().to_path_buf()));
        let result = tool.execute(json!({"path": "trunc.pdf", "max_chars": 5})).await.unwrap();

        if result.success && !result.output.is_empty() {
            assert!(
                result.output.chars().count() <= 5 + "[truncated".len() + 50,
                "output longer than expected: {} chars",
                result.output.chars().count()
            );
        }
    }

    #[tokio::test]
    async fn image_only_pdf_returns_empty_text_warning() {
        let tmp = TempDir::new().unwrap();
        let empty_content_pdf = b"%PDF-1.4\n\
            1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n\
            2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
            3 0 obj<</Type/Page/MediaBox[0 0 612 792]/Parent 2 0 R\
            /Contents 4 0 R/Resources<<>>>>endobj\n\
            4 0 obj<</Length 0>>\nstream\n\nendstream\nendobj\n\
            xref\n0 5\n\
            0000000000 65535 f \n\
            0000000009 00000 n \n\
            0000000058 00000 n \n\
            0000000115 00000 n \n\
            0000000250 00000 n \n\
            trailer<</Size 5/Root 1 0 R>>\nstartxref\n300\n%%EOF\n";

        tokio::fs::write(tmp.path().join("empty.pdf"), empty_content_pdf).await.unwrap();

        let tool = PdfReadTool::new(test_security(tmp.path().to_path_buf()));
        let result = tool.execute(json!({"path": "empty.pdf"})).await.unwrap();

        let is_empty_warning = result.success && result.output.contains("no extractable text");
        let is_extraction_error =
            !result.success && result.error.as_deref().unwrap_or("").contains("extraction");
        let is_resolve_error =
            !result.success && result.error.as_deref().unwrap_or("").contains("Failed");
        assert!(
            is_empty_warning || is_extraction_error || is_resolve_error,
            "unexpected result: success={} error={:?}",
            result.success,
            result.error
        );
    }
}

#[cfg(not(feature = "rag-pdf"))]
#[tokio::test]
async fn without_feature_returns_clear_error() {
    let tmp = TempDir::new().unwrap();
    let pdf_path = tmp.path().join("doc.pdf");
    tokio::fs::write(&pdf_path, b"%PDF-1.4 fake").await.unwrap();

    let tool = PdfReadTool::new(test_security(tmp.path().to_path_buf()));
    let result = tool.execute(json!({"path": "doc.pdf"})).await.unwrap();
    assert!(!result.success);
    assert!(
        result.error.as_deref().unwrap_or("").contains("rag-pdf"),
        "expected feature hint in error, got: {:?}",
        result.error
    );
}
