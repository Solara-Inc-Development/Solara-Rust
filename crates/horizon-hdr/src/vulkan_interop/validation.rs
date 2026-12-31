//! Pure-safe Vulkan extension name validation and post-hoc denylist filtering.
#![deny(unsafe_code)]

/// Maximum number of extra instance or device extensions accepted from mods.
pub(crate) const MAX_EXTRA_EXTENSIONS: usize = 64;
/// Maximum byte length of a single Vulkan extension name (`VK_MAX_EXTENSION_NAME_SIZE` is 256).
pub(crate) const MAX_EXTENSION_NAME_BYTES: usize = 256;

/// Device extensions that alter `wgpu-hal` allocator or feature expectations when appended
/// post-hoc after `physical_device_features` has already been queried, unless `wgpu-hal` itself
/// enabled them.
///
/// `VK_KHR_buffer_device_address` is not one: it is opened with its feature in
/// [`super::open_vulkan_device_with_extensions`].
const DENYLISTED_POSTHOC_DEVICE_EXTENSIONS: &[&str] = &["VK_EXT_buffer_device_address"];

/// Validate and deduplicate requested Vulkan extension names:
/// - Rejects empty strings, embedded NULs, non-ASCII, whitespace, and control characters.
/// - Rejects names with byte length `>= MAX_EXTENSION_NAME_BYTES` (must leave room for the C NUL byte).
/// - Caps the returned list at `MAX_EXTRA_EXTENSIONS`.
pub(crate) fn validate_extension_names(names: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in names {
        if out.len() >= MAX_EXTRA_EXTENSIONS {
            log::warn!(
                "Solara-Rust Vulkan interop: ignoring extension '{raw}' (limit {MAX_EXTRA_EXTENSIONS})"
            );
            break;
        }
        if raw.is_empty()
            || raw.len() >= MAX_EXTENSION_NAME_BYTES
            || !raw.bytes().all(|b| b.is_ascii_graphic())
        {
            log::warn!("Solara-Rust Vulkan interop: ignoring invalid extension name '{raw}'");
            continue;
        }
        if !out.iter().any(|existing| existing == raw) {
            out.push(raw.clone());
        }
    }
    out
}

/// Filter out device extensions that are unsafe to append post-hoc after
/// `wgpu-hal` has already evaluated `physical_device_features`.
pub(crate) fn filter_posthoc_device_extensions(names: &[String]) -> Vec<String> {
    let validated = validate_extension_names(names);
    let mut out = Vec::with_capacity(validated.len());
    for name in validated {
        if DENYLISTED_POSTHOC_DEVICE_EXTENSIONS.contains(&name.as_str()) {
            log::warn!(
                "Solara-Rust Vulkan interop: ignoring post-hoc device extension '{name}' \
                 (requires matching feature struct before wgpu-hal device open)"
            );
            continue;
        }
        out.push(name);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_validation_rejects_invalid_and_deduplicates() {
        let inputs = vec![
            "".to_owned(),
            "VK_KHR_swapchain".to_owned(),
            "VK_KHR_swapchain".to_owned(),
            "bad space".to_owned(),
            "bad\0nul".to_owned(),
            "non_ascii_ü".to_owned(),
            "x".repeat(MAX_EXTENSION_NAME_BYTES),
            "x".repeat(MAX_EXTENSION_NAME_BYTES - 1),
            "VK_KHR_external_semaphore".to_owned(),
        ];
        assert_eq!(
            validate_extension_names(&inputs),
            vec![
                "VK_KHR_swapchain".to_owned(),
                "x".repeat(MAX_EXTENSION_NAME_BYTES - 1),
                "VK_KHR_external_semaphore".to_owned(),
            ]
        );
    }

    #[test]
    fn extension_validation_caps_count() {
        let inputs: Vec<String> = (0..100).map(|i| format!("VK_EXT_test_{i}")).collect();
        let validated = validate_extension_names(&inputs);
        assert_eq!(validated.len(), MAX_EXTRA_EXTENSIONS);
    }

    #[test]
    fn denylist_blocks_the_buffer_device_address_without_a_feature_of_its_own() {
        let inputs = vec![
            "VK_KHR_buffer_device_address".to_owned(),
            "VK_EXT_buffer_device_address".to_owned(),
            "VK_KHR_external_memory".to_owned(),
        ];
        assert_eq!(
            filter_posthoc_device_extensions(&inputs),
            vec![
                "VK_KHR_buffer_device_address".to_owned(),
                "VK_KHR_external_memory".to_owned()
            ]
        );
    }
}
