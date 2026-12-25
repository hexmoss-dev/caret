//! Vulkan physical device selection, DRM modifier probing, and frame command recording.

use std::ffi::CStr;

use ash::{ext, khr, vk};

use super::{FORMAT, Frame, LINEAR, Sharing, Tiling};
use crate::gpu::{During, FRAMES_IN_FLIGHT, GpuError, color_range, rank};
use crate::renderer::Buffer;

pub(super) struct Chosen {
    pub(super) physical: vk::PhysicalDevice,
    pub(super) family: u32,
    pub(super) extensions: Vec<&'static CStr>,
}

/// The device that is GPU `node`, or else the best one, that can `share` images where
/// asked, and its queue family that draws.
pub(super) fn choose_device(
    instance: &ash::Instance,
    node: Option<u64>,
    share: bool,
) -> Result<Chosen, GpuError> {
    let needed: &[&CStr] = if share {
        &[
            khr::external_memory_fd::NAME,
            ext::external_memory_dma_buf::NAME,
        ]
    } else {
        &[]
    };
    let known = [
        khr::external_memory_fd::NAME,
        ext::external_memory_dma_buf::NAME,
        ext::image_drm_format_modifier::NAME,
        khr::external_semaphore_fd::NAME,
        ext::queue_family_foreign::NAME,
        ext::physical_device_drm::NAME,
    ];
    // SAFETY: the instance is live.
    let devices =
        unsafe { instance.enumerate_physical_devices() }.during("vkEnumeratePhysicalDevices")?;
    let mut best: Option<(u32, Chosen)> = None;
    for physical in devices {
        // SAFETY: the physical device came from this instance.
        let properties = unsafe { instance.get_physical_device_properties(physical) };
        if properties.api_version < vk::API_VERSION_1_3 {
            continue;
        }
        // SAFETY: as above.
        let offered =
            unsafe { instance.enumerate_device_extension_properties(physical) }.unwrap_or_default();
        let extensions: Vec<&'static CStr> = known
            .into_iter()
            .filter(|name| {
                offered
                    .iter()
                    .any(|offered| offered.extension_name_as_c_str() == Ok(*name))
            })
            .collect();
        if !needed.iter().all(|name| extensions.contains(name)) {
            continue;
        }
        // SAFETY: as above.
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let Some(family) = families
            .iter()
            .position(|family| family.queue_flags.contains(vk::QueueFlags::GRAPHICS))
        else {
            continue;
        };
        let is_node = node.is_some_and(|node| {
            extensions.contains(&ext::physical_device_drm::NAME)
                && nodes(instance, physical).contains(&node)
        });
        let rank = if is_node {
            0
        } else {
            1 + rank(properties.device_type)
        };
        if best.as_ref().is_none_or(|(best, _)| rank < *best) {
            best = Some((
                rank,
                Chosen {
                    physical,
                    family: family as u32,
                    extensions,
                },
            ));
        }
    }
    best.map(|(_, chosen)| chosen).ok_or(GpuError::NoDevice)
}

/// How `device` shares its images in the `modifiers` the compositor takes, or linearly
/// without the extension `has` for modifiers; none when it shares in none of them.
pub(super) fn dmabufs(
    instance: &ash::Instance,
    physical: vk::PhysicalDevice,
    device: &ash::Device,
    has: &[&CStr],
    modifiers: &[u64],
) -> Option<Sharing> {
    let modifier_of = has
        .contains(&ext::image_drm_format_modifier::NAME)
        .then(|| ext::image_drm_format_modifier::Device::new(instance, device));
    let tiling = if modifier_of.is_some() {
        Tiling::Modifiers(shared_modifiers(instance, physical, modifiers)?)
    } else {
        Tiling::Linear
    };
    Some(Sharing::Dmabufs {
        memory_fd: khr::external_memory_fd::Device::new(instance, device),
        modifier_of,
        tiling,
    })
}

/// The DRM device numbers of a GPU, its primary and render nodes.
fn nodes(instance: &ash::Instance, physical: vk::PhysicalDevice) -> Vec<u64> {
    let mut drm = vk::PhysicalDeviceDrmPropertiesEXT::default();
    let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut drm);
    // SAFETY: the device comes from this instance, and has the extension.
    unsafe { instance.get_physical_device_properties2(physical, &mut properties) };
    let node = |major: i64, minor: i64| {
        Some(rustix::fs::makedev(
            u32::try_from(major).ok()?,
            u32::try_from(minor).ok()?,
        ))
    };
    let mut nodes = Vec::new();
    if drm.has_primary == vk::TRUE {
        nodes.extend(node(drm.primary_major, drm.primary_minor));
    }
    if drm.has_render == vk::TRUE {
        nodes.extend(node(drm.render_major, drm.render_minor));
    }
    nodes
}

/// Those of the compositor's `modifiers`, or linear where it names none, that the device
/// draws in and shares; none when there are none.
fn shared_modifiers(
    instance: &ash::Instance,
    physical: vk::PhysicalDevice,
    modifiers: &[u64],
) -> Option<Vec<u64>> {
    let usable = usable_modifiers(instance, physical);
    let wanted: &[u64] = if modifiers.is_empty() {
        &[LINEAR]
    } else {
        modifiers
    };
    let chosen: Vec<u64> = wanted
        .iter()
        .copied()
        .filter(|modifier| usable.contains(modifier))
        .collect();
    (!chosen.is_empty()).then_some(chosen)
}

/// The modifiers the device draws `FORMAT` in and shares, in one memory plane.
fn usable_modifiers(instance: &ash::Instance, physical: vk::PhysicalDevice) -> Vec<u64> {
    let mut list = vk::DrmFormatModifierPropertiesList2EXT::default();
    let mut properties = vk::FormatProperties2::default().push_next(&mut list);
    // SAFETY: the chain is valid for the call; this one asks the count.
    unsafe {
        instance.get_physical_device_format_properties2(physical, FORMAT, &mut properties);
    }
    let mut modifiers = vec![
        vk::DrmFormatModifierProperties2EXT::default();
        list.drm_format_modifier_count as usize
    ];
    let mut list = vk::DrmFormatModifierPropertiesList2EXT::default()
        .drm_format_modifier_properties(&mut modifiers);
    let mut properties = vk::FormatProperties2::default().push_next(&mut list);
    // SAFETY: as above, with room for every modifier.
    unsafe {
        instance.get_physical_device_format_properties2(physical, FORMAT, &mut properties);
    }
    modifiers
        .iter()
        .filter(|properties| {
            properties.drm_format_modifier_plane_count == 1
                && properties
                    .drm_format_modifier_tiling_features
                    .contains(vk::FormatFeatureFlags2::COLOR_ATTACHMENT)
        })
        .map(|properties| properties.drm_format_modifier)
        .filter(|&modifier| exportable(instance, physical, modifier))
        .collect()
}

fn exportable(instance: &ash::Instance, physical: vk::PhysicalDevice, modifier: u64) -> bool {
    let mut with_modifier = vk::PhysicalDeviceImageDrmFormatModifierInfoEXT::default()
        .drm_format_modifier(modifier)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let mut external = vk::PhysicalDeviceExternalImageFormatInfo::default()
        .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let info = vk::PhysicalDeviceImageFormatInfo2::default()
        .format(FORMAT)
        .ty(vk::ImageType::TYPE_2D)
        .tiling(vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT)
        .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
        .push_next(&mut with_modifier)
        .push_next(&mut external);
    let mut shared = vk::ExternalImageFormatProperties::default();
    let mut properties = vk::ImageFormatProperties2::default().push_next(&mut shared);
    // SAFETY: the chains are valid for the call.
    let known = unsafe {
        instance.get_physical_device_image_format_properties2(physical, &info, &mut properties)
    };
    known.is_ok()
        && shared
            .external_memory_properties
            .external_memory_features
            .contains(vk::ExternalMemoryFeatureFlags::EXPORTABLE)
}

/// Whether a binary semaphore of the device can be handed out as a sync file.
pub(super) fn exports_sync_files(instance: &ash::Instance, physical: vk::PhysicalDevice) -> bool {
    let info = vk::PhysicalDeviceExternalSemaphoreInfo::default()
        .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
    let mut properties = vk::ExternalSemaphoreProperties::default();
    // SAFETY: the info and the properties are valid for the call.
    unsafe {
        instance.get_physical_device_external_semaphore_properties(
            physical,
            &info,
            &mut properties,
        );
    }
    properties
        .external_semaphore_features
        .contains(vk::ExternalSemaphoreFeatureFlags::EXPORTABLE)
}

/// The command pool and what each frame in flight records and signals with.
pub(super) fn make_frames(
    device: &ash::Device,
    family: u32,
    sync_files: bool,
) -> Result<(vk::CommandPool, Vec<Frame>), GpuError> {
    let info = vk::CommandPoolCreateInfo::default()
        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
        .queue_family_index(family);
    // SAFETY: the device is live.
    let pool = unsafe { device.create_command_pool(&info, None) }.during("vkCreateCommandPool")?;
    let info = vk::CommandBufferAllocateInfo::default()
        .command_pool(pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(FRAMES_IN_FLIGHT as u32);
    // SAFETY: the pool is this device's.
    let buffers =
        unsafe { device.allocate_command_buffers(&info) }.during("vkAllocateCommandBuffers")?;
    let mut frames = Vec::with_capacity(FRAMES_IN_FLIGHT);
    for commands in buffers {
        let info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        // SAFETY: the device is live; the infos live through the calls.
        let done = unsafe { device.create_fence(&info, None) }.during("vkCreateFence")?;
        let drawn = if sync_files {
            let mut export = vk::ExportSemaphoreCreateInfo::default()
                .handle_types(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
            let info = vk::SemaphoreCreateInfo::default().push_next(&mut export);
            // SAFETY: as above.
            Some(unsafe { device.create_semaphore(&info, None) }.during("vkCreateSemaphore")?)
        } else {
            None
        };
        frames.push(Frame {
            commands,
            done,
            drawn,
        });
    }
    Ok((pool, frames))
}

/// Starts recording into `commands` a frame that draws over all of `image`.
pub(super) fn begin(
    device: &ash::Device,
    commands: vk::CommandBuffer,
    image: vk::Image,
) -> Result<(), GpuError> {
    // What the image held is cleared, so it is taken back from the compositor without
    // its contents.
    let to_drawing = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
        .dst_access_mask(vk::AccessFlags2::COLOR_ATTACHMENT_WRITE)
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        .image(image)
        .subresource_range(color_range())];
    // SAFETY: the caller waited for the GPU to finish with the command buffer.
    unsafe {
        device
            .reset_command_buffer(commands, vk::CommandBufferResetFlags::empty())
            .during("vkResetCommandBuffer")?;
        device
            .begin_command_buffer(
                commands,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .during("vkBeginCommandBuffer")?;
        device.cmd_pipeline_barrier2(
            commands,
            &vk::DependencyInfo::default().image_memory_barriers(&to_drawing),
        );
    }
    Ok(())
}

/// Ends the frame in `commands` with `image`, `extent` large, copied into `copy` for the
/// CPU to read.
pub(super) fn end_copied(
    device: &ash::Device,
    commands: vk::CommandBuffer,
    image: vk::Image,
    copy: &Buffer,
    extent: vk::Extent2D,
) -> Result<(), GpuError> {
    let to_copy = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
        .src_access_mask(vk::AccessFlags2::COLOR_ATTACHMENT_WRITE)
        .dst_stage_mask(vk::PipelineStageFlags2::COPY)
        .dst_access_mask(vk::AccessFlags2::TRANSFER_READ)
        .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
        .image(image)
        .subresource_range(color_range())];
    let region = [vk::BufferImageCopy::default()
        .image_subresource(
            vk::ImageSubresourceLayers::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .layer_count(1),
        )
        .image_extent(vk::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        })];
    let to_host = [vk::BufferMemoryBarrier2::default()
        .src_stage_mask(vk::PipelineStageFlags2::COPY)
        .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
        .dst_stage_mask(vk::PipelineStageFlags2::HOST)
        .dst_access_mask(vk::AccessFlags2::HOST_READ)
        .buffer(copy.handle)
        .size(vk::WHOLE_SIZE)];
    // SAFETY: the command buffer is recording, and the buffer holds a frame of `extent`.
    unsafe {
        device.cmd_pipeline_barrier2(
            commands,
            &vk::DependencyInfo::default().image_memory_barriers(&to_copy),
        );
        device.cmd_copy_image_to_buffer(
            commands,
            image,
            vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
            copy.handle,
            &region,
        );
        device.cmd_pipeline_barrier2(
            commands,
            &vk::DependencyInfo::default().buffer_memory_barriers(&to_host),
        );
        device
            .end_command_buffer(commands)
            .during("vkEndCommandBuffer")?;
    }
    Ok(())
}

/// Ends the frame in `commands`, handing `image` from queue family `mine` to `foreign`.
pub(super) fn end(
    device: &ash::Device,
    commands: vk::CommandBuffer,
    image: vk::Image,
    mine: u32,
    foreign: u32,
) -> Result<(), GpuError> {
    let to_compositor = [vk::ImageMemoryBarrier2::default()
        .src_stage_mask(vk::PipelineStageFlags2::COLOR_ATTACHMENT_OUTPUT)
        .src_access_mask(vk::AccessFlags2::COLOR_ATTACHMENT_WRITE)
        .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
        .new_layout(vk::ImageLayout::GENERAL)
        .src_queue_family_index(mine)
        .dst_queue_family_index(foreign)
        .image(image)
        .subresource_range(color_range())];
    // SAFETY: the command buffer is recording.
    unsafe {
        device.cmd_pipeline_barrier2(
            commands,
            &vk::DependencyInfo::default().image_memory_barriers(&to_compositor),
        );
        device
            .end_command_buffer(commands)
            .during("vkEndCommandBuffer")?;
    }
    Ok(())
}
