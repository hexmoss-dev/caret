//! The Vulkan device a window draws with: its images, shared with the compositor, are
//! in [`shared`].

#![expect(unsafe_code, reason = "Vulkan is only reached through ash's raw calls")]

use ash::vk;

pub mod shared;

#[derive(Debug, thiserror::Error)]
pub enum GpuError {
    #[error("loading Vulkan: {0}")]
    Load(#[from] ash::LoadingError),
    #[error("{call}: {result}")]
    Call {
        call: &'static str,
        result: vk::Result,
    },
    #[error("no device can draw the window with Vulkan 1.3")]
    NoDevice,
    #[error("the shaders are not SPIR-V")]
    Shader,
    #[error("the device cannot share its images with the compositor")]
    Unshareable,
}

pub trait During<T> {
    fn during(self, call: &'static str) -> Result<T, GpuError>;
}

impl<T> During<T> for Result<T, vk::Result> {
    fn during(self, call: &'static str) -> Result<T, GpuError> {
        self.map_err(|result| GpuError::Call { call, result })
    }
}

/// Frames recorded while earlier ones are still drawn.
const FRAMES_IN_FLIGHT: usize = 2;

/// How well a device of `kind` draws, the best first.
fn rank(kind: vk::PhysicalDeviceType) -> u32 {
    match kind {
        vk::PhysicalDeviceType::DISCRETE_GPU => 0,
        vk::PhysicalDeviceType::INTEGRATED_GPU => 1,
        vk::PhysicalDeviceType::VIRTUAL_GPU => 2,
        vk::PhysicalDeviceType::CPU => 4,
        _ => 3,
    }
}

fn color_range() -> vk::ImageSubresourceRange {
    vk::ImageSubresourceRange::default()
        .aspect_mask(vk::ImageAspectFlags::COLOR)
        .level_count(1)
        .layer_count(1)
}
