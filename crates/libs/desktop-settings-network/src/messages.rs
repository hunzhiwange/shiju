use iced::widget::text_editor;
use crate::state::GatewaySettingsTab;

#[derive(Debug, Clone)]
pub enum BrowserMessage {
    Refresh,
    Install,
    InstallCompleted(Result<String, String>),
    EnabledToggled(bool),
    AllowedDomainsChanged(String),
    AllowedDomainsEdited(desktop_ui_controls::system_settings_common::tag_editor::DelimitedTagEdit),
    AllowedDomainsEditorAction(text_editor::Action),
    BrowserOpenChanged(String),
    SessionNameChanged(String),
    BackendChanged(String),
    NativeHeadlessToggled(bool),
    NativeWebdriverUrlChanged(String),
    NativeChromePathChanged(String),
    ComputerUseEndpointChanged(String),
    ComputerUseApiKeyChanged(String),
    ComputerUseTimeoutMsChanged(String),
    ComputerUseAllowRemoteEndpointToggled(bool),
    ComputerUseWindowAllowlistChanged(String),
    ComputerUseWindowAllowlistEdited(desktop_ui_controls::system_settings_common::tag_editor::DelimitedTagEdit),
    ComputerUseMaxCoordinateXChanged(String),
    ComputerUseMaxCoordinateYChanged(String),
}

#[derive(Debug, Clone)]
pub enum GatewayMessage {
    Refresh,
    TabSelected(GatewaySettingsTab),
    PortChanged(u16),
    HostChanged(String),
    AuthEnabledToggled(bool),
    OpenAddSkeyModal,
    CloseAddSkeyModal,
    NewSkeyNameChanged(String),
    NewSkeyUserIdChanged(String),
    NewSkeyChanged(String),
    NewSkeyExpiresAtChanged(String),
    NewSkeyCalendarToggled,
    NewSkeyCalendarClosed,
    NewSkeyExpiresDateSelected(String),
    NewSkeyExpiresMonthChanged(i32),
    NewSkeyExpiresAtCleared,
    AddSkey,
    CopyLastCreatedSkey,
    ClearLastCreatedSkeyCopied,
    SkeyEnabledToggled(usize, bool),
    RemoveSkey(usize),
    RequirePairingToggled(bool),
    AllowPublicBindToggled(bool),
    TrustForwardedHeadersToggled(bool),
    NewPairedTokenChanged(String),
    AddPairedToken,
    RemovePairedToken(usize),
    PairRateLimitPerMinuteChanged(u32),
    WebhookRateLimitPerMinuteChanged(u32),
    RateLimitMaxKeysChanged(u32),
    IdempotencyTtlSecsChanged(u32),
    IdempotencyMaxKeysChanged(u32),
    ServiceCommandRequested(String),
    ServiceCommandCompleted(String, Result<String, String>),
    ServiceRecoveryCompleted(String, Result<(), String>),
    CopyServiceCommand(String),
    ClearCopiedServiceCommand(String),
    ConfirmDangerServiceCommand(String),
    CancelDangerServiceCommand,
    HelpOpen,
    HelpClose,
}

#[derive(Debug, Clone)]
pub enum GatewayClientMessage {
    OpenManager,
    CloseManager,
    SelectServer(String),
    AddServer,
    RemoveServerRequested(String),
    RemoveServerConfirmed(String),
    RemoveServerCanceled,
    NameChanged(String),
    HostChanged(String),
    PortChanged(u16),
    PlatformIdChanged(String),
    CompanyIdChanged(String),
    UserIdChanged(String),
    SkeyChanged(String),
    Save,
    HelpOpen,
    HelpClose,
}

#[derive(Debug, Clone)]
pub enum HttpRequestMessage {
    Refresh,
    EnabledToggled(bool),
    NewAllowedDomainChanged(String),
    AddAllowedDomain,
    RemoveAllowedDomain(usize),
    MaxResponseSizeChanged(u32),
    TimeoutSecsChanged(u32),
    UserAgentChanged(String),
}

#[derive(Debug, Clone)]
pub enum WebSearchMessage {
    Refresh,
    EnabledToggled(bool),
    ProviderChanged(String),
    ApiKeyChanged(String),
    ApiUrlChanged(String),
    BraveApiKeyChanged(String),
    MaxResultsChanged(String),
    TimeoutSecsChanged(String),
    UserAgentChanged(String),
    HelpOpen,
    HelpClose,
}

#[derive(Debug, Clone)]
pub enum TunnelMessage {
    ProviderChanged(String),
    CloudflareTokenChanged(String),
    TailscaleFunnelToggled(bool),
    TailscaleHostnameChanged(String),
    NgrokAuthTokenChanged(String),
    NgrokDomainChanged(String),
    CustomStartCommandChanged(String),
    CustomHealthUrlChanged(String),
    CustomUrlPatternChanged(String),
}
