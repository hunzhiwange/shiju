pub const MAX_PENDING_IMAGE_RELOADS: usize = 4;

#[derive(Debug, Clone, Default)]
pub struct PendingImageReloadQueue {
    scope_key: Option<String>,
    ids: Vec<String>,
}

impl PendingImageReloadQueue {
    pub fn set_scope_key(&mut self, scope_key: impl Into<String>) {
        self.scope_key = Some(scope_key.into());
    }

    pub fn scope_key(&self) -> Option<&str> {
        self.scope_key.as_deref()
    }

    pub fn enqueue(&mut self, image_id: &str) -> Result<(), String> {
        let image_id = image_id.trim();
        if image_id.is_empty() {
            return Err("image_id must be non-empty".to_string());
        }
        if self.ids.iter().any(|existing| existing == image_id) {
            return Ok(());
        }
        if self.ids.len() >= MAX_PENDING_IMAGE_RELOADS {
            return Err(format!(
                "pending image reload queue is full (max {MAX_PENDING_IMAGE_RELOADS})"
            ));
        }
        self.ids.push(image_id.to_string());
        Ok(())
    }

    pub fn peek(&self) -> &[String] {
        &self.ids
    }

    pub fn take_all(&mut self) -> Vec<String> {
        std::mem::take(&mut self.ids)
    }

    pub fn clear(&mut self) {
        self.ids.clear();
    }
}
