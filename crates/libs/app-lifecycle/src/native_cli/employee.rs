use super::{Channel, HostPlatform, Recipe};
use vw_api_app_identity::AppId;

pub(super) const RECIPES: &[Recipe] = &[Recipe {
    app: AppId::ShiJu,
    executable: "shiju",
    platforms: &[
        HostPlatform::MacosArm64,
        HostPlatform::MacosX64,
        HostPlatform::LinuxArm64,
        HostPlatform::LinuxX64,
        HostPlatform::WindowsArm64,
        HostPlatform::WindowsX64,
    ],
    channel: Channel::HostRelease,
}];
