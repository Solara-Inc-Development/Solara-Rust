//! Solara-Rust's native WGSL shader packs (docs/api/shaders.md): WGSL written against
//! the renderer's stages, described by `horizon-shaders.toml` and shipped as
//! a folder or a `.hshader`. This crate reads and checks packs; the game, the
//! launcher and the registry all use it, so a pack is judged the same way
//! everywhere.
pub mod bundled;
pub mod check;
pub mod inputs;
pub mod kept;
pub mod manifest;
pub mod package;
pub mod reference;
pub mod stages;

pub use check::{Problem, Report, check};
pub use inputs::{Frame, OptionalFrameFields};
pub use manifest::{
    API, Blend, Coverage, Fog, Hand, Jitter, LightColor, MANIFEST, Manifest, Material, OptionKind,
    OptionPage, PackOption, PackTexture, PageItem, Primaries, SCHEMA, SkyClouds, SpriteTag, Stage,
    TextureSource,
};
pub use package::{Declared, EXTENSION, Pack};
pub use stages::{Composed, StageKind, compose, compose_scene};

/// Solara-Rust's native WGSL shader pack API facade.
pub mod solara_shader_api {
    pub use super::{
        API, Blend, Composed, Coverage, Declared, EXTENSION, Fog, Frame, Hand, Jitter, LightColor,
        MANIFEST, Manifest, Material, OptionKind, OptionPage, OptionalFrameFields, Pack,
        PackOption, PackTexture, PageItem, Primaries, Problem, Report, SCHEMA, SkyClouds,
        SpriteTag, Stage, StageKind, TextureSource, bundled, check, compose, compose_scene, inputs,
        kept, manifest, package, reference, stages,
    };
}
