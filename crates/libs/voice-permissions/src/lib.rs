use anyhow::{Result, bail};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Permission {
    Microphone,
    SpeechRecognition,
    InputMonitoring,
    Accessibility,
    ScreenRecording,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionStatus {
    Unknown,
    NotDetermined,
    Granted,
    Denied,
    Restricted,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoiceCapability {
    Recording,
    Transcription,
    GlobalKeyListening,
    TextInsertion,
    ScreenSharing,
}

impl VoiceCapability {
    pub fn permission(self) -> Permission {
        match self {
            Self::Recording => Permission::Microphone,
            Self::Transcription => Permission::SpeechRecognition,
            Self::GlobalKeyListening => Permission::InputMonitoring,
            Self::TextInsertion => Permission::Accessibility,
            Self::ScreenSharing => Permission::ScreenRecording,
        }
    }
}

pub trait PermissionBackend {
    fn query(&self, permission: Permission) -> PermissionStatus;
    fn request(&self, permission: Permission) -> Result<()>;
    fn open_settings(&self, permission: Permission) -> Result<()>;
}

pub struct VoicePermissions<B> {
    backend: B,
}
impl<B: PermissionBackend> VoicePermissions<B> {
    pub fn new(backend: B) -> Self {
        Self { backend }
    }
    pub fn refresh(&self, permission: Permission) -> PermissionStatus {
        self.backend.query(permission)
    }
    pub fn request_from_user_action(&self, permission: Permission) -> Result<()> {
        match self.refresh(permission) {
            PermissionStatus::Granted => Ok(()),
            PermissionStatus::Restricted => bail!("{permission:?} permission is restricted"),
            PermissionStatus::Unsupported => bail!("{permission:?} permission is unsupported"),
            PermissionStatus::Denied => self.backend.open_settings(permission),
            PermissionStatus::Unknown | PermissionStatus::NotDetermined => {
                self.backend.request(permission)
            }
        }
    }
    pub fn wait_from_user_action(
        &self,
        permission: Permission,
        timeout: std::time::Duration,
        cancelled: impl Fn() -> bool,
    ) -> Result<PermissionStatus> {
        if cancelled() {
            bail!("授权已取消。");
        }
        let initial = self.refresh(permission);
        match initial {
            PermissionStatus::Granted
            | PermissionStatus::Restricted
            | PermissionStatus::Unsupported => return Ok(initial),
            PermissionStatus::Denied => {
                self.backend.open_settings(permission)?;
                return Ok(initial);
            }
            PermissionStatus::Unknown | PermissionStatus::NotDetermined => {
                self.backend.request(permission)?;
            }
        }
        let started = std::time::Instant::now();
        loop {
            if cancelled() {
                bail!("授权已取消。");
            }
            let status = self.refresh(permission);
            if !matches!(status, PermissionStatus::Unknown | PermissionStatus::NotDetermined) {
                return Ok(status);
            }
            if started.elapsed() >= timeout {
                bail!("等待系统授权超时，请检查系统权限后重试。");
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    pub fn open_settings_from_user_action(&self, permission: Permission) -> Result<()> {
        self.backend.open_settings(permission)
    }
    pub fn start<T>(
        &self,
        capability: VoiceCapability,
        operation: impl FnOnce() -> Result<T>,
    ) -> Result<T> {
        let permission = capability.permission();
        let status = self.refresh(permission);
        if status != PermissionStatus::Granted {
            bail!("{permission:?} permission is {status:?}; cannot start {capability:?}");
        }
        operation()
    }
}

pub struct SystemPermissions;

#[cfg(target_os = "macos")]
impl PermissionBackend for SystemPermissions {
    fn query(&self, permission: Permission) -> PermissionStatus {
        permissions_macos::query(permission)
    }
    fn request(&self, permission: Permission) -> Result<()> {
        permissions_macos::request(permission)
    }
    fn open_settings(&self, permission: Permission) -> Result<()> {
        permissions_macos::open_settings(permission)
    }
}

#[cfg(not(target_os = "macos"))]
impl PermissionBackend for SystemPermissions {
    fn query(&self, _: Permission) -> PermissionStatus {
        PermissionStatus::Unsupported
    }
    fn request(&self, permission: Permission) -> Result<()> {
        bail!("{permission:?} permission is unsupported on this platform")
    }
    fn open_settings(&self, permission: Permission) -> Result<()> {
        bail!("{permission:?} settings are unsupported on this platform")
    }
}

#[cfg(target_os = "macos")]
pub mod permissions_macos;

#[cfg(test)]
mod permissions_tests;
#[cfg(test)]
mod system_tests;
