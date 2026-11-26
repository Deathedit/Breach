//! Vulkan GPUs, in the order `kyty_emulator --gpu <index>` counts them.
//!
//! KytyPS5 (b3d8c04, `vulkanWindow.cpp`) indexes the raw
//! `vkEnumeratePhysicalDevices` list, so Breach enumerates the same way through
//! the system Vulkan loader rather than through wgpu, whose adapter order differs.

use std::ffi::CStr;

use ash::vk;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gpu {
    /// The `--gpu` value.
    pub index: u32,
    pub name: String,
    pub kind: GpuKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuKind {
    Discrete,
    Integrated,
    Virtual,
    Cpu,
    Other,
}

impl GpuKind {
    pub fn label(self) -> &'static str {
        match self {
            GpuKind::Discrete => "Discrete",
            GpuKind::Integrated => "Integrated",
            GpuKind::Virtual => "Virtual",
            GpuKind::Cpu => "Software",
            GpuKind::Other => "Other",
        }
    }

    fn from_vk(t: vk::PhysicalDeviceType) -> Self {
        match t {
            vk::PhysicalDeviceType::DISCRETE_GPU => GpuKind::Discrete,
            vk::PhysicalDeviceType::INTEGRATED_GPU => GpuKind::Integrated,
            vk::PhysicalDeviceType::VIRTUAL_GPU => GpuKind::Virtual,
            vk::PhysicalDeviceType::CPU => GpuKind::Cpu,
            _ => GpuKind::Other,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("Vulkan loader not found: {0}")]
    Loader(String),
    #[error("Vulkan call failed: {0}")]
    Vulkan(vk::Result),
}

/// List the Vulkan physical devices. Creates and destroys a bare instance.
pub fn list() -> Result<Vec<Gpu>, GpuError> {
    // SAFETY: loading the system Vulkan loader; `Entry` keeps the library alive
    // for as long as it and the instance below are used.
    let entry = unsafe { ash::Entry::load() }.map_err(|e| GpuError::Loader(e.to_string()))?;
    let app = vk::ApplicationInfo::default()
        .application_name(c"breach")
        .api_version(vk::API_VERSION_1_1);
    let info = vk::InstanceCreateInfo::default().application_info(&app);
    // SAFETY: `info` and `app` outlive the call; no layers or extensions.
    let instance = unsafe { entry.create_instance(&info, None) }.map_err(GpuError::Vulkan)?;
    // SAFETY: `instance` is valid until destroyed at the end of this function,
    // and the physical-device handles are only used before that.
    let result = unsafe {
        instance.enumerate_physical_devices().map(|devices| {
            devices
                .into_iter()
                .enumerate()
                .map(|(i, pd)| {
                    let props = instance.get_physical_device_properties(pd);
                    let name = props
                        .device_name_as_c_str()
                        .map(CStr::to_string_lossy)
                        .map(|s| s.trim().to_owned())
                        .unwrap_or_else(|_| format!("Device {i}"));
                    Gpu {
                        index: i as u32,
                        name,
                        kind: GpuKind::from_vk(props.device_type),
                    }
                })
                .collect()
        })
    };
    // SAFETY: nothing created from `instance` is still alive.
    unsafe { instance.destroy_instance(None) };
    result.map_err(GpuError::Vulkan)
}
