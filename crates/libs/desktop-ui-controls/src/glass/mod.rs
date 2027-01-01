mod ambient_glow;
mod edge_fade;
mod surface;

pub use ambient_glow::{
    AMBIENT_GLOW_MAX_PARTICLES, AmbientGlowProgram, StardustParticle, ambient_glow_layer,
    ambient_glow_layer_from_tokens, ambient_glow_particles,
};
pub use config_ui::VisualQualityMode;
pub use desktop_theme::{
    ActiveThemeSkin, AmbientGlowStyle, ChromeDensity, GlassStyle, ResolvedGlassTokens,
    WindowBackdropPreference, resolve_glass_tokens,
};
pub use edge_fade::{FadeEdge, edge_fade_strip, edge_fade_style, with_vertical_edge_fade};
pub use surface::{
    GlassElevation, GlassSurfaceConfig, SpecularRimStyle, glass_container_style, glass_surface,
    resolve_specular_rim_style, specular_rim_overlay,
};

#[cfg(test)]
#[path = "glass_tests.rs"]
mod glass_tests;
