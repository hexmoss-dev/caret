//! A device that draws frames into images it shares as dmabufs, for the window to hand
//! over one at a time, each with a sync file that signals once it is drawn. A device that
//! cannot share its images, as one drawing in software, has each frame copied back into
//! memory for the window to hand over as pixels.

use std::ffi::CStr;
use std::os::fd::{FromRawFd, OwnedFd};

use ash::{ext, khr, vk};

use super::{During, FRAMES_IN_FLIGHT, GpuError, color_range, rank};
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
    physical: vk::PhysicalDevice,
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
        let shared = Self::start(node, modifiers, true).and_then(|mut gpu| {
            // A device may name what it cannot allocate: llvmpipe fails to make memory it
            // exports.
            gpu.resize(1, 1)?;
            Ok(gpu)
        });
        match shared {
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
        let sharing = if share {
            let Some(sharing) = dmabufs(&instance, physical, &device, &has, modifiers) else {
                // SAFETY: nothing was made from the device yet.
                unsafe {
                    device.destroy_device(None);
                    instance.destroy_instance(None);
                }
                return Err(GpuError::Unshareable);
            };
            sharing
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
            physical,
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
        let signals: Vec<_> = frame
            .drawn
            .iter()
            .map(|&drawn| {
                vk::SemaphoreSubmitInfo::default()
                    .semaphore(drawn)
                    .stage_mask(vk::PipelineStageFlags2::ALL_COMMANDS)
            })
            .collect();
        let buffers = [vk::CommandBufferSubmitInfo::default().command_buffer(frame.commands)];
        let submit = [vk::SubmitInfo2::default()
            .command_buffer_infos(&buffers)
            .signal_semaphore_infos(&signals)];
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
        let Sharing::Dmabufs {
            tiling: shared_tiling,
            ..
        } = &self.sharing
        else {
            return Ok((self.make_copied_image()?, None));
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
                width: self.extent.width,
                height: self.extent.height,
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
        let device = &self.device;
        // SAFETY: the info and its chain live through the call.
        let image = unsafe { device.create_image(&info, None) }.during("vkCreateImage")?;
        let made = self.share(image);
        if made.is_err() {
            // SAFETY: the image was just made, and nothing uses it.
            unsafe { device.destroy_image(image, None) };
        }
        made.map(|(image, exported)| (image, Some(exported)))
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
        // SAFETY: the physical device came from this instance.
        let properties = unsafe {
            self.instance
                .get_physical_device_memory_properties(self.physical)
        };
        let made = (|| {
            // SAFETY: the image is this device's.
            let wanted = unsafe { device.get_image_memory_requirements(handle) };
            let kind = memory_type(
                &properties,
                wanted.memory_type_bits,
                vk::MemoryPropertyFlags::DEVICE_LOCAL,
            )
            .or_else(|| {
                memory_type(
                    &properties,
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
                match make_buffer(
                    device,
                    &properties,
                    size,
                    vk::BufferUsageFlags::TRANSFER_DST,
                ) {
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

    /// Binds memory to `image` that it can be shared in, and hands it out.
    fn share(&self, image: vk::Image) -> Result<(Image, Exported), GpuError> {
        let device = &self.device;
        let Sharing::Dmabufs {
            memory_fd,
            modifier_of,
            ..
        } = &self.sharing
        else {
            return Err(GpuError::Unshareable);
        };
        let modifier = match modifier_of {
            Some(modifier_of) => {
                let mut properties = vk::ImageDrmFormatModifierPropertiesEXT::default();
                // SAFETY: the image was made with modifiers.
                unsafe {
                    modifier_of.get_image_drm_format_modifier_properties(image, &mut properties)
                }
                .during("vkGetImageDrmFormatModifierPropertiesEXT")?;
                properties.drm_format_modifier
            }
            None => LINEAR,
        };
        // SAFETY: the image is this device's.
        let wanted = unsafe { device.get_image_memory_requirements(image) };
        // SAFETY: the physical device came from this instance.
        let memory = unsafe {
            self.instance
                .get_physical_device_memory_properties(self.physical)
        };
        let types = &memory.memory_types[..memory.memory_type_count as usize];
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
            let view = unsafe { device.create_image_view(&view_info, None) }
                .during("vkCreateImageView")?;
            Ok((
                Image {
                    handle: image,
                    memory,
                    view,
                    copy: None,
                },
                Exported {
                    fd,
                    width: self.extent.width,
                    height: self.extent.height,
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

struct Chosen {
    physical: vk::PhysicalDevice,
    family: u32,
    extensions: Vec<&'static CStr>,
}

/// The device that is GPU `node`, or else the best one, that can `share` images where
/// asked, and its queue family that draws.
fn choose_device(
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
fn dmabufs(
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
fn exports_sync_files(instance: &ash::Instance, physical: vk::PhysicalDevice) -> bool {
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
fn make_frames(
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
fn begin(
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
fn end_copied(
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
fn end(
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

#[cfg(test)]
mod tests {
    use std::os::fd::AsRawFd;

    use rustix::event::{PollFd, PollFlags, Timespec};

    use super::{ARGB8888, IMAGES, LINEAR, SharedGpu};
    use crate::renderer::{Constants, Job};

    fn cleared_to(background: [f32; 4]) -> Job {
        Job {
            panes: Vec::new(),
            generation: 0,
            entries: Vec::new(),
            uploads: Vec::new(),
            constants: Constants::default(),
            quads: Vec::new(),
            under: 0,
            background,
        }
    }

    #[test]
    #[ignore = "needs a GPU that shares its images as dmabufs"]
    fn a_frame_is_drawn_into_a_shared_image_and_its_fence_signals() {
        let mut gpu = SharedGpu::new(None, &[]).expect("a device that shares images");
        let images = gpu.resize(64, 32).expect("the images");
        assert_eq!(images.len(), IMAGES);
        assert_eq!(gpu.extent(), (64, 32));
        let image = &images[1];
        assert!(image.fd.as_raw_fd() >= 0);
        assert_eq!((image.width, image.height), (64, 32));
        assert_eq!((image.fourcc, image.modifier), (ARGB8888, LINEAR));
        assert!(image.stride >= 64 * 4);
        assert!(image.offset < image.stride);

        let drawn = gpu
            .draw(1, &mut cleared_to([0.0, 0.0, 1.0, 1.0]))
            .expect("drawing")
            .expect("a frame");
        assert_eq!(drawn.image, 1);
        assert!(
            drawn.changes.is_none(),
            "a first frame changes all of the image"
        );
        if let Some(fence) = &drawn.fence {
            let mut ready = [PollFd::new(fence, PollFlags::IN)];
            let timeout = Timespec {
                tv_sec: 5,
                tv_nsec: 0,
            };
            assert_eq!(rustix::event::poll(&mut ready, Some(&timeout)), Ok(1));
        }
        let again = gpu.draw(2, &mut cleared_to([0.0, 0.0, 1.0, 1.0]));
        assert!(again.expect("drawing").is_none(), "nothing changed");
    }

    #[test]
    #[ignore = "needs a Vulkan device"]
    fn a_frame_read_back_holds_its_pixels() {
        let mut gpu = SharedGpu::start(None, &[], false).expect("a device");
        assert!(gpu.resize(8, 4).expect("the images").is_empty());
        let drawn = gpu
            .draw(0, &mut cleared_to([0.0, 0.0, 1.0, 1.0]))
            .expect("drawing")
            .expect("a frame");
        assert!(drawn.fence.is_none());
        let pixels = drawn.pixels.expect("the frame's pixels");
        assert_eq!((pixels.width, pixels.height), (8, 4));
        assert_eq!(pixels.bytes.len(), 8 * 4 * 4);
        assert!(
            pixels
                .bytes
                .chunks(4)
                .all(|pixel| pixel == [255, 0, 0, 255]),
            "blue, blue first: {:?}",
            &pixels.bytes[..4]
        );
    }
}
