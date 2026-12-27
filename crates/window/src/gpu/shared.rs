//! A device that draws frames into images it shares as dmabufs, for the window to hand
//! over one at a time, each with a sync file that signals once it is drawn. A device that
//! cannot share its images, as one drawing in software, has each frame copied back into
//! memory for the window to hand over as pixels.

mod device;

#[cfg(test)]
mod tests;

use std::os::fd::{FromRawFd, OwnedFd};

use ash::{ext, khr, vk};

use self::device::{
    Chosen, begin, choose_device, dmabufs, end, end_copied, exports_sync_files, make_frames,
};
use super::{During, FRAMES_IN_FLIGHT, GpuError, color_range};
use crate::renderer::{Buffer, Job, Renderer, destroy_buffer, make_buffer, memory_type};

/// DRM's code for pixels of four bytes, blue first and alpha last, as Vulkan's
/// `B8G8R8A8` lays them out.
pub const ARGB8888: u32 = u32::from_le_bytes(*b"AR24");
const FORMAT: vk::Format = vk::Format::B8G8R8A8_UNORM;
const LINEAR: u64 = 0;

/// Images a frame is drawn into while the others are shown or waited for.
pub const IMAGES: usize = 3;

/// An image as the compositor takes it: one plane of `fd`.
pub struct Exported {
    pub fd: OwnedFd,
    pub width: u32,
    pub height: u32,
    pub fourcc: u32,
    pub modifier: u64,
    pub stride: u32,
    pub offset: u32,
}

/// A frame drawn into one of the images.
pub struct Drawn {
    pub image: usize,
    /// What differs from the frame drawn before, in device pixels; none when all of it
    /// may.
    pub changes: Option<Vec<vk::RectLayerKHR>>,
    /// Signals once the frame is drawn; none when it was drawn before it was handed over.
    pub fence: Option<OwnedFd>,
    /// The frame copied back, from a device that cannot share its images.
    pub pixels: Option<Pixels>,
}

/// A frame as premultiplied ARGB8888 pixels, `width` by `height`, row after row with
/// nothing between.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

struct Image {
    handle: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    /// What the image is copied into, read back.
    copy: Option<Buffer>,
}

struct Frame {
    commands: vk::CommandBuffer,
    done: vk::Fence,
    /// Signalled with the frame and exported as its sync file, where the device can.
    drawn: Option<vk::Semaphore>,
}

/// How frames leave the device.
enum Sharing {
    /// In images the compositor reads.
    Dmabufs {
        memory_fd: khr::external_memory_fd::Device,
        modifier_of: Option<ext::image_drm_format_modifier::Device>,
        tiling: Tiling,
    },
    /// Copied back into memory.
    ReadBack,
}

/// How the images are laid out in memory.
enum Tiling {
    /// In one of these modifiers, those the compositor takes first.
    Modifiers(Vec<u64>),
    /// Row after row, on a device that names no modifiers.
    Linear,
}

pub struct SharedGpu {
    _entry: ash::Entry,
    instance: ash::Instance,
    memory: vk::PhysicalDeviceMemoryProperties,
    device: ash::Device,
    family: u32,
    queue: vk::Queue,
    sharing: Sharing,
    semaphore_fd: Option<khr::external_semaphore_fd::Device>,
    /// The compositor is a queue family of its own to hand images to.
    foreign: bool,
    pool: vk::CommandPool,
    renderer: Renderer,
    frames: Vec<Frame>,
    frame: usize,
    images: Vec<Image>,
    extent: vk::Extent2D,
}

// SAFETY: the device's handles may be used from any thread, one at a time, which owning
// the value ensures; the mapped pointers are reached only through it.
unsafe impl Send for SharedGpu {}

impl SharedGpu {
    /// A device that shares its images, the GPU `node` (a DRM device number) where there is
    /// one, taking the `modifiers` the compositor takes ARGB8888 in, or linear ones where
    /// it names none; else one whose frames are read back.
    ///
    /// # Errors
    ///
    /// When no device draws with Vulkan 1.3, or it cannot be started.
    pub fn new(node: Option<u64>, modifiers: &[u64]) -> Result<Self, GpuError> {
        match Self::start(node, modifiers, true) {
            Ok(gpu) => Ok(gpu),
            Err(error) => {
                tracing::info!("frames are read back, as no device shares its images: {error}");
                Self::start(node, modifiers, false)
            }
        }
    }

    fn start(node: Option<u64>, modifiers: &[u64], share: bool) -> Result<Self, GpuError> {
        // SAFETY: loading the system's Vulkan loader runs its initialisation, which is
        // what any Vulkan program does.
        let entry = unsafe { ash::Entry::load()? };
        let application = vk::ApplicationInfo::default()
            .application_name(c"Caret")
            .api_version(vk::API_VERSION_1_3);
        let info = vk::InstanceCreateInfo::default().application_info(&application);
        // SAFETY: the create info and what it points to live through the call.
        let instance = unsafe { entry.create_instance(&info, None) }.during("vkCreateInstance")?;
        let chosen = match choose_device(&instance, node, share) {
            Ok(chosen) => chosen,
            Err(error) => {
                // SAFETY: nothing was made from the instance.
                unsafe { instance.destroy_instance(None) };
                return Err(error);
            }
        };
        let Chosen {
            physical,
            family,
            extensions: has,
        } = chosen;
        let mut extensions = Vec::new();
        if share {
            extensions.extend([
                khr::external_memory_fd::NAME.as_ptr(),
                ext::external_memory_dma_buf::NAME.as_ptr(),
            ]);
            let optional = [
                ext::image_drm_format_modifier::NAME,
                khr::external_semaphore_fd::NAME,
                ext::queue_family_foreign::NAME,
            ];
            extensions.extend(
                optional
                    .iter()
                    .filter(|name| has.contains(name))
                    .map(|name| name.as_ptr()),
            );
        }
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(family)
            .queue_priorities(&priorities)];
        let mut vulkan13 = vk::PhysicalDeviceVulkan13Features::default()
            .dynamic_rendering(true)
            .synchronization2(true);
        let info = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queues)
            .enabled_extension_names(&extensions)
            .push_next(&mut vulkan13);
        // SAFETY: the physical device came from this instance, and the infos live
        // through the call.
        let device = match unsafe { instance.create_device(physical, &info, None) } {
            Ok(device) => device,
            Err(result) => {
                // SAFETY: nothing else was made from the instance.
                unsafe { instance.destroy_instance(None) };
                return Err(GpuError::Call {
                    call: "vkCreateDevice",
                    result,
                });
            }
        };
        // SAFETY: the family was asked for with one queue.
        let queue = unsafe { device.get_device_queue(family, 0) };
        // SAFETY: the physical device came from this instance.
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        let sharing = if share {
            match setup_sharing(&instance, physical, &device, &memory, &has, modifiers) {
                Ok(sharing) => sharing,
                Err(error) => {
                    // SAFETY: nothing else was made from the device yet.
                    unsafe {
                        device.destroy_device(None);
                        instance.destroy_instance(None);
                    }
                    return Err(error);
                }
            }
        } else {
            Sharing::ReadBack
        };
        let semaphore_fd = (share
            && has.contains(&khr::external_semaphore_fd::NAME)
            && exports_sync_files(&instance, physical))
        .then(|| khr::external_semaphore_fd::Device::new(&instance, &device));
        let (pool, frames) = make_frames(&device, family, semaphore_fd.is_some())?;
        let renderer = Renderer::new(&instance, physical, &device, FORMAT, FRAMES_IN_FLIGHT)?;
        Ok(Self {
            _entry: entry,
            instance,
            memory,
            device,
            family,
            queue,
            sharing,
            semaphore_fd,
            foreign: share && has.contains(&ext::queue_family_foreign::NAME),
            pool,
            renderer,
            frames,
            frame: 0,
            images: Vec::new(),
            extent: vk::Extent2D::default(),
        })
    }

    /// Makes the images again at `width` by `height` device pixels, which every frame
    /// after is drawn at, and hands them out to be shared; none when frames are read
    /// back.
    ///
    /// # Errors
    ///
    /// When the device is lost, out of memory, or cannot share them.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<Vec<Exported>, GpuError> {
        self.destroy_images()?;
        self.renderer.forget_presented();
        self.extent = vk::Extent2D { width, height };
        let mut exported = Vec::with_capacity(IMAGES);
        for _ in 0..IMAGES {
            let (image, shared) = self.make_image()?;
            self.images.push(image);
            exported.extend(shared);
        }
        Ok(exported)
    }

    /// The size the images were last made at.
    pub fn extent(&self) -> (u32, u32) {
        (self.extent.width, self.extent.height)
    }

    /// Takes in what `job` brings without drawing it: the glyphs and the panes' rows, which
    /// later frames build on.
    ///
    /// # Errors
    ///
    /// When the device is lost.
    pub fn take(&mut self, job: &mut Job) -> Result<(), GpuError> {
        self.renderer.take(&self.device, job)
    }

    /// Draws `job` into image `image`, which nothing reads any more; none when the frame
    /// would look as the last one did.
    ///
    /// # Errors
    ///
    /// When the device is lost or out of memory.
    pub fn draw(&mut self, image: usize, job: &mut Job) -> Result<Option<Drawn>, GpuError> {
        self.renderer.take(&self.device, job)?;
        let Some(target) = self.images.get(image) else {
            return Ok(None);
        };
        let changes = self.renderer.changes(job, self.extent);
        if changes.as_ref().is_some_and(Vec::is_empty) {
            return Ok(None);
        }
        let frame = &self.frames[self.frame];
        let device = &self.device;
        // SAFETY: the fence is this device's.
        unsafe { device.wait_for_fences(&[frame.done], true, u64::MAX) }
            .during("vkWaitForFences")?;
        // SAFETY: the fence was waited on, so the GPU is done with the frame.
        unsafe { device.reset_fences(&[frame.done]) }.during("vkResetFences")?;
        let foreign = if self.foreign {
            vk::QUEUE_FAMILY_FOREIGN_EXT
        } else {
            vk::QUEUE_FAMILY_IGNORED
        };
        let mine = if self.foreign {
            self.family
        } else {
            vk::QUEUE_FAMILY_IGNORED
        };
        begin(device, frame.commands, target.handle)?;
        self.renderer.record(
            device,
            frame.commands,
            self.frame,
            target.view,
            self.extent,
            job,
        )?;
        match &target.copy {
            Some(copy) => end_copied(device, frame.commands, target.handle, copy, self.extent)?,
            None => end(device, frame.commands, target.handle, mine, foreign)?,
        }
        let signal = frame.drawn.map(|drawn| {
            vk::SemaphoreSubmitInfo::default()
                .semaphore(drawn)
                .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
        });
        let signals = signal.as_slice();
        let buffers = [vk::CommandBufferSubmitInfo::default().command_buffer(frame.commands)];
        let submit = [vk::SubmitInfo2::default()
            .command_buffer_infos(&buffers)
            .signal_semaphore_infos(signals)];
        // SAFETY: the command buffer is recorded, and the fence was reset above.
        unsafe { device.queue_submit2(self.queue, &submit, frame.done) }
            .during("vkQueueSubmit2")?;
        let fence = if let (Some(drawn), Some(semaphore_fd)) = (frame.drawn, &self.semaphore_fd) {
            let info = vk::SemaphoreGetFdInfoKHR::default()
                .semaphore(drawn)
                .handle_type(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD);
            // SAFETY: the semaphore was made exportable as a sync file, and its signal was
            // just submitted.
            let fd =
                unsafe { semaphore_fd.get_semaphore_fd(&info) }.during("vkGetSemaphoreFdKHR")?;
            // -1 says the frame is drawn already.
            // SAFETY: a file Vulkan handed over, owned from here.
            (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) })
        } else {
            // SAFETY: the fence is this device's.
            unsafe { device.wait_for_fences(&[frame.done], true, u64::MAX) }
                .during("vkWaitForFences")?;
            None
        };
        let pixels = target.copy.as_ref().map(|copy| {
            let length = self.extent.width as usize * self.extent.height as usize * 4;
            // SAFETY: the copy is done, the fence waited on, and the buffer holds a frame
            // of this extent in coherent memory mapped for as long as it lives.
            let bytes = unsafe { std::slice::from_raw_parts(copy.mapped, length) }.to_vec();
            Pixels {
                width: self.extent.width,
                height: self.extent.height,
                bytes,
            }
        });
        self.renderer.presented(job, self.extent);
        self.frame = (self.frame + 1) % FRAMES_IN_FLIGHT;
        Ok(Some(Drawn {
            image,
            changes,
            fence,
            pixels,
        }))
    }

    fn make_image(&self) -> Result<(Image, Option<Exported>), GpuError> {
        if matches!(self.sharing, Sharing::ReadBack) {
            return Ok((self.make_copied_image()?, None));
        }
        make_dmabuf_image(&self.device, &self.memory, &self.sharing, self.extent)
            .map(|(image, exported)| (image, Some(exported)))
    }

    /// An image only the device reads, and the buffer each frame is copied back into.
    fn make_copied_image(&self) -> Result<Image, GpuError> {
        let info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(FORMAT)
            .extent(vk::Extent3D {
                width: self.extent.width,
                height: self.extent.height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);
        let device = &self.device;
        // SAFETY: the info lives through the call.
        let handle = unsafe { device.create_image(&info, None) }.during("vkCreateImage")?;
        let properties = &self.memory;
        let made = (|| {
            // SAFETY: the image is this device's.
            let wanted = unsafe { device.get_image_memory_requirements(handle) };
            let kind = memory_type(
                properties,
                wanted.memory_type_bits,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .or_else(|| {
                memory_type(
                    properties,
                    wanted.memory_type_bits,
                    vk::MemoryPropertyFlags::empty(),
                )
            })
            .ok_or(GpuError::NoDevice)?;
            let info = vk::MemoryAllocateInfo::default()
                .allocation_size(wanted.size)
                .memory_type_index(kind);
            // SAFETY: the info lives through the call.
            let memory =
                unsafe { device.allocate_memory(&info, None) }.during("vkAllocateMemory")?;
            let viewed = (|| {
                // SAFETY: the memory was allocated for this image.
                unsafe { device.bind_image_memory(handle, memory, 0) }
                    .during("vkBindImageMemory")?;
                let view_info = vk::ImageViewCreateInfo::default()
                    .image(handle)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(FORMAT)
                    .subresource_range(color_range());
                // SAFETY: the image is bound.
                let view = unsafe { device.create_image_view(&view_info, None) }
                    .during("vkCreateImageView")?;
                let size = u64::from(self.extent.width) * u64::from(self.extent.height) * 4;
                match make_buffer(device, properties, size, vk::BufferUsageFlags::TRANSFER_DST) {
                    Ok(copy) => Ok((view, copy)),
                    Err(error) => {
                        // SAFETY: nothing uses the view yet.
                        unsafe { device.destroy_image_view(view, None) };
                        Err(error)
                    }
                }
            })();
            match viewed {
                Ok((view, copy)) => Ok(Image {
                    handle,
                    memory,
                    view,
                    copy: Some(copy),
                }),
                Err(error) => {
                    // SAFETY: nothing uses the memory yet.
                    unsafe { device.free_memory(memory, None) };
                    Err(error)
                }
            }
        })();
        if made.is_err() {
            // SAFETY: the image was just made, and nothing uses it.
            unsafe { device.destroy_image(handle, None) };
        }
        made
    }

    fn destroy_images(&mut self) -> Result<(), GpuError> {
        if self.images.is_empty() {
            return Ok(());
        }
        // Frames being drawn may still use them.
        // SAFETY: the device is live.
        unsafe { self.device.device_wait_idle() }.during("vkDeviceWaitIdle")?;
        for image in self.images.drain(..) {
            // SAFETY: the device is idle, and what the compositor holds of the memory
            // stays with its own files.
            unsafe {
                self.device.destroy_image_view(image.view, None);
                self.device.destroy_image(image.handle, None);
                self.device.free_memory(image.memory, None);
            }
            if let Some(copy) = &image.copy {
                destroy_buffer(&self.device, copy);
            }
        }
        Ok(())
    }
}

impl Drop for SharedGpu {
    fn drop(&mut self) {
        if let Err(error) = self.destroy_images() {
            tracing::warn!("letting go of the shared images: {error}");
        }
        // SAFETY: the device is idle after waiting, and everything below was made from
        // it or from the instance, which go last.
        unsafe {
            let _ = self.device.device_wait_idle();
            self.renderer.destroy(&self.device);
            for frame in self.frames.drain(..) {
                if let Some(drawn) = frame.drawn {
                    self.device.destroy_semaphore(drawn, None);
                }
                self.device.destroy_fence(frame.done, None);
            }
            self.device.destroy_command_pool(self.pool, None);
            self.device.destroy_device(None);
            self.instance.destroy_instance(None);
        }
    }
}

fn setup_sharing(
    instance: &ash::Instance,
    physical: vk::PhysicalDevice,
    device: &ash::Device,
    memory_props: &vk::PhysicalDeviceMemoryProperties,
    has: &[&std::ffi::CStr],
    modifiers: &[u64],
) -> Result<Sharing, GpuError> {
    let sharing =
        dmabufs(instance, physical, device, has, modifiers).ok_or(GpuError::Unshareable)?;
    probe_dmabuf(device, memory_props, &sharing)?;
    Ok(sharing)
}

/// Verifies a single 1x1 dmabuf export succeeds before building pipelines and atlas:
/// software Vulkan drivers may advertise dmabuf extensions they cannot allocate.
fn probe_dmabuf(
    device: &ash::Device,
    memory_props: &vk::PhysicalDeviceMemoryProperties,
    sharing: &Sharing,
) -> Result<(), GpuError> {
    let (probe, _exported) = make_dmabuf_image(
        device,
        memory_props,
        sharing,
        vk::Extent2D {
            width: 1,
            height: 1,
        },
    )?;
    // SAFETY: the probe image was never submitted to any queue.
    unsafe {
        device.destroy_image_view(probe.view, None);
        device.destroy_image(probe.handle, None);
        device.free_memory(probe.memory, None);
    }
    Ok(())
}

fn make_dmabuf_image(
    device: &ash::Device,
    memory_props: &vk::PhysicalDeviceMemoryProperties,
    sharing: &Sharing,
    extent: vk::Extent2D,
) -> Result<(Image, Exported), GpuError> {
    let Sharing::Dmabufs {
        memory_fd,
        modifier_of,
        tiling: shared_tiling,
    } = sharing
    else {
        return Err(GpuError::Unshareable);
    };
    let mut list = vk::ImageDrmFormatModifierListCreateInfoEXT::default();
    let tiling = match shared_tiling {
        Tiling::Modifiers(modifiers) => {
            list = list.drm_format_modifiers(modifiers);
            vk::ImageTiling::DRM_FORMAT_MODIFIER_EXT
        }
        Tiling::Linear => vk::ImageTiling::LINEAR,
    };
    let mut external = vk::ExternalMemoryImageCreateInfo::default()
        .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let mut info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(FORMAT)
        .extent(vk::Extent3D {
            width: extent.width,
            height: extent.height,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(tiling)
        .usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .push_next(&mut external);
    if matches!(shared_tiling, Tiling::Modifiers(_)) {
        info = info.push_next(&mut list);
    }
    // SAFETY: the info and its chain live through the call.
    let image = unsafe { device.create_image(&info, None) }.during("vkCreateImage")?;
    let made = share_dmabuf(
        device,
        memory_props,
        memory_fd,
        modifier_of.as_ref(),
        image,
        extent,
    );
    if made.is_err() {
        // SAFETY: the image was just made, and nothing uses it.
        unsafe { device.destroy_image(image, None) };
    }
    made
}

fn share_dmabuf(
    device: &ash::Device,
    memory_props: &vk::PhysicalDeviceMemoryProperties,
    memory_fd: &khr::external_memory_fd::Device,
    modifier_of: Option<&ext::image_drm_format_modifier::Device>,
    image: vk::Image,
    extent: vk::Extent2D,
) -> Result<(Image, Exported), GpuError> {
    let modifier = match modifier_of {
        Some(modifier_of) => {
            let mut properties = vk::ImageDrmFormatModifierPropertiesEXT::default();
            // SAFETY: the image was made with modifiers.
            unsafe { modifier_of.get_image_drm_format_modifier_properties(image, &mut properties) }
                .during("vkGetImageDrmFormatModifierPropertiesEXT")?;
            properties.drm_format_modifier
        }
        None => LINEAR,
    };
    // SAFETY: the image is this device's.
    let wanted = unsafe { device.get_image_memory_requirements(image) };
    let types = &memory_props.memory_types[..memory_props.memory_type_count as usize];
    let fits = |index: &usize| wanted.memory_type_bits & (1 << index) != 0;
    let index = (0..types.len())
        .filter(fits)
        .find(|&index| {
            types[index]
                .property_flags
                .contains(vk::MemoryPropertyFlags::DEVICE_LOCAL)
        })
        .or_else(|| (0..types.len()).find(fits))
        .ok_or(GpuError::Unshareable)?;
    let mut export = vk::ExportMemoryAllocateInfo::default()
        .handle_types(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let info = vk::MemoryAllocateInfo::default()
        .allocation_size(wanted.size)
        .memory_type_index(index as u32)
        .push_next(&mut export)
        .push_next(&mut dedicated);
    // SAFETY: the info and its chain live through the call.
    let memory = unsafe { device.allocate_memory(&info, None) }.during("vkAllocateMemory")?;
    let shared = (|| {
        // SAFETY: the memory was allocated for this image.
        unsafe { device.bind_image_memory(image, memory, 0) }.during("vkBindImageMemory")?;
        let info = vk::MemoryGetFdInfoKHR::default()
            .memory(memory)
            .handle_type(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT);
        // SAFETY: the memory was allocated exportable as a dmabuf.
        let fd = unsafe { memory_fd.get_memory_fd(&info) }.during("vkGetMemoryFdKHR")?;
        // SAFETY: a file Vulkan handed over, owned from here.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        let aspect = if modifier_of.is_some() {
            vk::ImageAspectFlags::MEMORY_PLANE_0_EXT
        } else {
            vk::ImageAspectFlags::COLOR
        };
        // SAFETY: the image is bound and has this plane.
        let layout = unsafe {
            device.get_image_subresource_layout(
                image,
                vk::ImageSubresource::default().aspect_mask(aspect),
            )
        };
        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(FORMAT)
            .subresource_range(color_range());
        // SAFETY: the image is bound.
        let view =
            unsafe { device.create_image_view(&view_info, None) }.during("vkCreateImageView")?;
        Ok((
            Image {
                handle: image,
                memory,
                view,
                copy: None,
            },
            Exported {
                fd,
                width: extent.width,
                height: extent.height,
                fourcc: ARGB8888,
                modifier,
                stride: u32::try_from(layout.row_pitch).map_err(|_| GpuError::Unshareable)?,
                offset: u32::try_from(layout.offset).map_err(|_| GpuError::Unshareable)?,
            },
        ))
    })();
    if shared.is_err() {
        // SAFETY: nothing uses the memory yet.
        unsafe { device.free_memory(memory, None) };
    }
    shared
}
