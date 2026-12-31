//! Vulkan/GL device opening, feature queries, and driver-managed pipeline cache helpers.

/// Opens a Vulkan device with `VK_EXT_hdr_metadata` too, when the GPU offers
/// it, so [`crate::set_metadata`] can tell the compositor the real peak brightness.
/// `None` leaves opening to wgpu.
#[cfg(not(target_vendor = "apple"))]
pub fn open_vulkan_device(
    adapter: &wgpu::Adapter,
    desc: &wgpu::DeviceDescriptor<'_>,
) -> Option<Result<(wgpu::Device, wgpu::Queue), wgpu::RequestDeviceError>> {
    use wgpu::hal::api::Vulkan;
    let open = {
        // Safety: only read and opened from here; dropped before wgpu takes it back.
        let hal = unsafe { adapter.as_hal::<Vulkan>() }?;
        let instance = hal.shared_instance().raw_instance();
        // Safety: the adapter's own physical device on its own instance.
        let offered =
            unsafe { instance.enumerate_device_extension_properties(hal.raw_physical_device()) }
                .ok()?
                .iter()
                .any(|e| e.extension_name_as_c_str() == Ok(ash::ext::hdr_metadata::NAME));
        if !offered {
            return None;
        }
        // Safety: what wgpu's own request_device does, with one more extension.
        unsafe {
            hal.open_with_callback(
                desc.required_features,
                &desc.required_limits,
                &desc.memory_hints,
                Some(Box::new(
                    |args: wgpu::hal::vulkan::CreateDeviceCallbackArgs| {
                        args.extensions.push(ash::ext::hdr_metadata::NAME);
                    },
                )),
            )
        }
        .ok()?
    };
    // Safety: opened from this adapter with exactly `desc`'s features.
    Some(unsafe { adapter.create_device_from_hal(open, desc) })
}

/// Whether a desktop GL 4.3+ adapter can submit an indexed indirect list in one call.
#[cfg(not(target_vendor = "apple"))]
pub fn gl_multi_draw(adapter: &wgpu::Adapter) -> bool {
    // Safety: only read a cached capability while holding the adapter guard.
    unsafe { adapter.as_hal::<wgpu::hal::api::Gles>() }
        .is_some_and(|gl| gl.supports_core_multi_draw())
}

/// The most draws one indirect multi-draw may hold on this Vulkan adapter and still be one
/// command: `maxDrawIndirectCount` with the `multiDrawIndirect` feature, 0 without it. Past that,
/// or without it, wgpu-hal issues one `vkCmdDrawIndexedIndirect` per draw, and wgpu reports
/// neither. `None` off Vulkan.
#[cfg(not(target_vendor = "apple"))]
pub fn vulkan_multi_draw_limit(adapter: &wgpu::Adapter) -> Option<u32> {
    use wgpu::hal::api::Vulkan;
    // Safety: only read from here; dropped before wgpu takes the adapter back.
    let hal = unsafe { adapter.as_hal::<Vulkan>() }?;
    let instance = hal.shared_instance().raw_instance();
    let device = hal.raw_physical_device();
    // Safety: the adapter's own physical device on its own instance.
    if unsafe { instance.get_physical_device_features(device) }.multi_draw_indirect == 0 {
        return Some(0);
    }
    // Safety: as above.
    let limits = unsafe { instance.get_physical_device_properties(device) }.limits;
    Some(limits.max_draw_indirect_count)
}

/// wgpu's opt-in to its `EXPERIMENTAL_*` features, which crates forbidding unsafe code cannot
/// construct directly: hardware ray queries and hardware mesh shaders, requested only when enabled.
pub fn experimental_features() -> wgpu::ExperimentalFeatures {
    // Safety: wgpu warns that its experimental features may have bugs that reach undefined
    // behaviour through safe calls. Solara-Rust accepts that only on explicit request.
    unsafe { wgpu::ExperimentalFeatures::enabled() }
}

/// Creates an empty driver-managed [`wgpu::PipelineCache`] when `device` supports
/// `PIPELINE_CACHE`. Safe because `data: None` passes no untrusted serialized cache bytes.
pub fn empty_pipeline_cache(
    device: &wgpu::Device,
    label: Option<&str>,
) -> Option<wgpu::PipelineCache> {
    if !device.features().contains(wgpu::Features::PIPELINE_CACHE) {
        return None;
    }
    // Safety: `data: None` with `fallback: true` allocates a fresh driver-managed cache
    // without loading any untrusted bytes.
    Some(unsafe {
        device.create_pipeline_cache(&wgpu::PipelineCacheDescriptor {
            label,
            data: None,
            fallback: true,
        })
    })
}
