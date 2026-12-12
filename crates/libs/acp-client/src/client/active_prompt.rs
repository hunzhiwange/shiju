use super::*;

impl AcpClient {
    pub fn has_active_prompt(&self) -> bool {
        self.active_prompt.lock().is_some()
    }

    pub async fn cancel(&self, session_id: impl AsRef<str>) -> Result<bool, AcpError> {
        let session_id = session_id.as_ref();
        let active_prompt = self.active_prompt.lock().clone();
        let Some(active_prompt) = active_prompt else {
            return Ok(false);
        };
        if active_prompt.session_id != session_id {
            return Ok(false);
        }

        self.cancelling_session_ids.lock().insert(session_id.to_string());
        #[cfg(all(
            target_os = "linux",
            target_env = "gnu",
            any(target_arch = "x86_64", target_arch = "aarch64")
        ))]
        active_prompt.sigit_reads.lock().clear();
        active_prompt.cancel_tx.send(true).map_err(|err| AcpError::Cancel(err.to_string()))?;
        Ok(true)
    }

    pub async fn request_cancel_active_prompt(&self) -> Result<bool, AcpError> {
        let active_prompt = self.active_prompt.lock().clone();
        let Some(active_prompt) = active_prompt else {
            return Ok(false);
        };
        self.cancel(active_prompt.session_id).await
    }

    pub async fn cancel_active_prompt(&self, wait_ms: u64) -> Result<bool, AcpError> {
        let active_prompt = self.active_prompt.lock().clone();
        let Some(active_prompt) = active_prompt else {
            return Ok(false);
        };

        let requested = self.cancel(&active_prompt.session_id).await?;
        if !requested || wait_ms == 0 {
            return Ok(requested);
        }

        let mut completed_rx = active_prompt.completed_rx.clone();
        if *completed_rx.borrow() {
            return Ok(true);
        }

        match timeout(Duration::from_millis(wait_ms), completed_rx.changed()).await {
            Ok(Ok(_)) | Ok(Err(_)) => Ok(true),
            Err(_) => Ok(false),
        }
    }

    pub(super) fn register_active_prompt(
        &self,
        session_id: String,
        cancel_tx: watch::Sender<bool>,
        completed_rx: watch::Receiver<bool>,
    ) {
        *self.active_prompt.lock() =
            Some(ActivePromptControl::new(session_id, cancel_tx, completed_rx));
    }

    pub(super) fn clear_active_prompt(&self, session_id: &str) {
        let mut active = self.active_prompt.lock();
        if active.as_ref().is_some_and(|prompt| prompt.session_id == session_id) {
            #[cfg(all(
                target_os = "linux",
                target_env = "gnu",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            if let Some(prompt) = active.as_ref() {
                prompt.sigit_reads.lock().clear();
            }
            *active = None;
        }
    }

    pub(super) fn update_active_prompt_session(&self, expected: &str, actual: String) {
        if let Some(active_prompt) = self.active_prompt.lock().as_mut()
            && active_prompt.session_id == expected
        {
            #[cfg(all(
                target_os = "linux",
                target_env = "gnu",
                any(target_arch = "x86_64", target_arch = "aarch64")
            ))]
            active_prompt.sigit_reads.lock().clear();
            active_prompt.session_id = actual;
        }
    }
}
