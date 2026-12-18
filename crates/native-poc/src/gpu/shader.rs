//! The gear shader's source.

pub(super) const SHADER: &str = concat!(
    include_str!("../studio_uniform.wgsl"),
    include_str!("../bones.wgsl"),
    include_str!("../scene.wgsl")
);

/// The gear shader, for the SSAO depth pre-pass's vertex stage.
pub(crate) fn gear_shader() -> &'static str {
    SHADER
}
