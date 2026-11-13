//! World root settings resolution and runtime helpers.

mod builder;
mod runtime;

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
pub(crate) use builder::resolve_world_root_from_config;
pub(crate) use builder::{resolve_world_root, WorldRootSettings};
pub(crate) use runtime::{apply_world_root_env, world_root_from_env};

const ANCHOR_MODE_ENV: &str = "SUBSTRATE_ANCHOR_MODE";
const ANCHOR_PATH_ENV: &str = "SUBSTRATE_ANCHOR_PATH";
