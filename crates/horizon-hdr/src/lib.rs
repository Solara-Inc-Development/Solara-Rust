//! HDR metadata for the swapchain: the Vulkan calls the game crate, which
//! forbids unsafe code, can't make itself. wgpu sets no HDR metadata, and
//! without it a compositor may clip or tone-map everything above 1.0 (80 nits)
//! of an scRGB swapchain.

mod device;
mod metadata;
pub mod vulkan_interop;
#[cfg(target_os = "linux")]
pub mod wayland;

pub use device::{empty_pipeline_cache, experimental_features};
#[cfg(not(target_vendor = "apple"))]
pub use device::{gl_multi_draw, open_vulkan_device, vulkan_multi_draw_limit};
pub use metadata::set_metadata;

/// While this is held, Metal compiles shaders on every core. On its own it keeps to a few compilers
/// at a time and leaves the rest to the app. Hold it only while there is nothing to draw, and one
/// at a time: a GPU has a single switch for this, and the first guard to go turns it off. Does
/// nothing before macOS 13.3 or on another system.
#[must_use = "Metal goes back to a few compilers when this is dropped"]
pub struct CompileOnAllCores(Option<wgpu::Device>);

impl CompileOnAllCores {
    pub fn new(device: &wgpu::Device) -> Self {
        Self(maximize_compilation(device, true).then(|| device.clone()))
    }
}

impl Drop for CompileOnAllCores {
    fn drop(&mut self) {
        if let Some(device) = &self.0 {
            maximize_compilation(device, false);
        }
    }
}

/// Sets `MTLDevice.shouldMaximizeConcurrentCompilation`, and says whether there is one to set.
#[cfg(target_os = "macos")]
fn maximize_compilation(device: &wgpu::Device, on: bool) -> bool {
    use objc2_metal::MTLDevice as _;
    if !objc2::available!(macos = 13.3) {
        return false;
    }
    // Safety: wgpu keeps the device alive while this guard lives, and only the switch is set.
    let Some(hal) = (unsafe { device.as_hal::<wgpu::hal::api::Metal>() }) else {
        return false;
    };
    hal.raw_device().setShouldMaximizeConcurrentCompilation(on);
    true
}

#[cfg(not(target_os = "macos"))]
fn maximize_compilation(_: &wgpu::Device, _: bool) -> bool {
    false
}

/// Solara-Rust's HDR metadata & Vulkan interop facade.
pub mod solara_hdr {
    #[cfg(target_os = "linux")]
    pub use super::wayland;
    pub use super::{
        CompileOnAllCores, empty_pipeline_cache, experimental_features, set_metadata,
        vulkan_interop,
    };
    #[cfg(not(target_vendor = "apple"))]
    pub use super::{gl_multi_draw, open_vulkan_device, vulkan_multi_draw_limit};
}
