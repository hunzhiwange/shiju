mod cache_sync;
mod client;
pub(crate) mod connectors;
mod installer;
pub(crate) mod knowledge;
mod models;
mod native;
mod package_version_cache;
#[cfg(test)]
mod shiju_knowledge_state_tests;
mod state;

pub(crate) use cache_sync::{SkillCacheSyncError, SkillCacheSyncReport, sync_business_skill_cache};
pub(crate) use client::{SkillHubClient, SkillHubError};
pub(crate) use native::{
    NativeShijuSkillPrepared, NativeShijuSkillState,
    prepare_native_shiju_skill,
};
#[cfg(not(target_arch = "wasm32"))]
pub(crate) use {installer::install_shiju_package, native::download_native_shiju_skill};
pub(crate) use installer::{
    ResolvedSkillDestination, ShijuInstallItem, ShijuInstallReport, ShijuInstallation,
    ShijuInstallationsReport, ShijuKeySyncOutcome, ShijuKeySyncReport, ShijuMultiInstallReport,
    ShijuTargetInstallation, ShijuTargetKeySync, ShijuTargetUninstall, ShijuUninstallReport,
    SkillInstallScope, SkillInstallSelection, SkillInstallTarget,
    install_shiju_archive_for_targets, resolve_skill_destinations,
    shiju_install_dir, shiju_install_path_label, shiju_installation,
    shiju_installations_for_targets, sync_shiju_key_for_targets, uninstall_shiju_for_targets,
    uninstall_shiju_package, version_is_newer,
};
pub(crate) use models::{
    CursorPage, InstalledSkill, MarketplaceSkill, Page, ShijuPackageId, ShijuPackageRelease,
    SkillDetail, SkillDownloadUrl, SkillTag, SkillVersion, SkillVersionContent, SystemSkill,
    TenantSkill,
};
pub(crate) use package_version_cache::{
    PackageVersionCacheEntry, load_package_version_cache, package_version_cache_path,
    write_package_version_cache,
};
pub(crate) use state::{
    ExpertHubSection, ExpertHubState, LoadState, MineFilterMenu, MineSkillStatus,
    PublicBatchActionKind, PublicBatchActionSnapshot, PublicBatchActionState, PublicBatchSummary,
    PublicDetailMode, PublicDetailState, PublicDetailTarget, PublicInstallAvailability,
    PublicInstallState, PublicMarketQuery, PublicSkillMarketState, PublicSkillTab,
    ShijuDirectInstallState, ShijuInstallGuideState, ShijuManualDownloadState,
    ShijuPackageRefreshState, ShijuPackageStatus, SkillActionKind, SkillActionState,
    SkillCacheSyncState, SkillDetailState, SkillListFilter, SkillTab, SkillVersionAction,
    SkillVersionDirection, parse_public_markdown,
};

#[cfg(test)]
mod state_tests;
