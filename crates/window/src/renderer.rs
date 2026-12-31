//! Drawing the cell grid and the window's frame: the pipelines, the glyph atlas texture,
//! the table of its entries, and for each frame in flight a copy of the cells, the
//! frame's quads and the pixels to upload.

#![expect(unsafe_code, reason = "Vulkan is only reached through ash's raw calls")]

mod damage;
mod resources;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::ops::Range;

use ash::vk;

use self::damage::{Mirror, Presented, Reach};
use self::resources::{bytes_of, make_atlas, make_pipeline, make_set_layout, make_sets};
use crate::atlas::{GpuGlyph, Upload};
use crate::gpu::{During, GpuError};
use crate::grid::GpuCell;

pub const TOP_LEFT: u32 = 1;
pub const TOP_RIGHT: u32 = 2;
pub const BOTTOM_RIGHT: u32 = 4;
pub const BOTTOM_LEFT: u32 = 8;
pub const ALL_CORNERS: u32 = TOP_LEFT | TOP_RIGHT | BOTTOM_RIGHT | BOTTOM_LEFT;

/// A rectangle as the shaders read it, in device pixels: filled, rounded, blurred into a
/// shadow, or showing an atlas entry.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Quad {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// 0xRRGGBBAA, not premultiplied; for an atlas entry, the colour of a mask and the
    /// opacity of a coloured one.
    pub color: u32,
    pub radius: f32,
    /// Which corners [`Self::radius`] rounds.
    pub corners: u32,
    /// The atlas entry plus one; zero for a filled rectangle.
    pub glyph: u32,
    /// How far the edges fade, inside and out, for a shadow.
    pub blur: f32,
    /// A rectangle left out, x, y, width and height, its corners those of
    /// [`Self::corners`] rounded by [`Self::cut_radius`]; none while its width is zero.
    pub cut: [f32; 4],
    pub cut_radius: f32,
}

/// What the shaders are given with each draw, laid out as `common.glsl` declares it.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Constants {
    pub viewport_width: f32,
    pub viewport_height: f32,
    pub cell_width: i32,
    pub cell_height: i32,
    pub origin_x: i32,
    pub origin_y: i32,
    pub columns: u32,
    pub pass: u32,
    pub cursor_column: i32,
    pub cursor_line: i32,
    pub cursor_shape: u32,
    pub cursor_color: u32,
    pub background: u32,
    pub selection: u32,
    pub baseline: i32,
    pub underline_top: i32,
    pub underline_thickness: i32,
    pub strikeout_top: i32,
    pub strikeout_thickness: i32,
    pub first: u32,
    pub top_clip_y: f32,
    pub top_alpha: f32,
}

/// The cursor covers two cells.
pub const CURSOR_WIDE: u32 = 16;
/// The window has the focus, so a block cursor is filled.
pub const CURSOR_FOCUSED: u32 = 32;

/// A pane's rows that changed since its last job, and how it is drawn; the renderer sets
/// where its cells start.
pub struct PaneJob {
    pub terminal: u32,
    pub columns: usize,
    /// The lines kept of it, and those drawn: all but the row under its view, unless it
    /// shows as the pane is drawn off its place.
    pub lines: usize,
    pub drawn: usize,
    /// Where it is on the surface; it stays inside while drawn off its place.
    pub area: vk::Rect2D,
    /// It looks different each frame, so that the next one comes when the compositor wants
    /// it, whether or not it moved by a whole pixel in this one.
    pub moving: bool,
    /// Line indices of each changed row.
    pub row_lines: Vec<usize>,
    /// Flat cells for `row_lines`, `columns` cells per changed row.
    pub row_cells: Vec<GpuCell>,
    pub constants: Constants,
}

/// What a frame shows, as the window hands it to be drawn.
pub struct Job {
    pub panes: Vec<PaneJob>,
    /// The atlas the glyphs are of.
    pub generation: u64,
    /// The atlas entries made since the last job, or all of them in a new atlas.
    pub entries: Vec<GpuGlyph>,
    pub uploads: Vec<Upload>,
    /// What the frame's quads are drawn with.
    pub constants: Constants,
    /// The window's frame: the first `under` quads drawn under the cells, the rest over
    /// them.
    pub quads: Vec<Quad>,
    pub under: usize,
    /// What the frame is cleared to, premultiplied.
    pub background: [f32; 4],
}

pub(crate) struct Buffer {
    pub(crate) handle: vk::Buffer,
    memory: vk::DeviceMemory,
    pub(crate) mapped: *mut u8,
    size: u64,
}

/// Glyph entries the table holds before it is made again, larger.
const GLYPHS: u64 = 4096;

/// Quads a frame's buffer holds before it is made again, larger.
const QUADS: u64 = 64;

pub struct Renderer {
    memory: vk::PhysicalDeviceMemoryProperties,
    set_layout: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    frame_pipeline: vk::Pipeline,
    pool: vk::DescriptorPool,
    sets: Vec<vk::DescriptorSet>,
    atlas: vk::Image,
    atlas_memory: vk::DeviceMemory,
    atlas_view: vk::ImageView,
    sampler: vk::Sampler,
    /// The atlas has its layout: it starts undefined.
    atlas_ready: bool,
    glyphs: Buffer,
    glyphs_written: usize,
    /// The atlas the texture and the table hold glyphs of.
    generation: u64,
    /// Every entry of that atlas, to write into a larger table.
    entries: Vec<GpuGlyph>,
    /// The cells of each pane drawn last, by terminal.
    mirrors: HashMap<u32, Mirror>,
    /// None when the surface shows nothing to go on from: the next frame changes it all.
    presented: Option<Presented>,
    reach: Reach,
    /// Glyphs to copy into the atlas texture with the next frame.
    uploads: Vec<Upload>,
    cells: Vec<Option<Buffer>>,
    /// For each frame's cells, the panes they hold: terminal, first cell, columns and
    /// lines.
    placed: Vec<Vec<(u32, usize, usize, usize)>>,
    quads: Vec<Buffer>,
    staging: Vec<Option<Buffer>>,
}

impl Renderer {
    pub fn new(
        instance: &ash::Instance,
        physical: vk::PhysicalDevice,
        device: &ash::Device,
        format: vk::Format,
        frames: usize,
    ) -> Result<Self, GpuError> {
        // SAFETY: the physical device came from this instance.
        let memory = unsafe { instance.get_physical_device_memory_properties(physical) };
        let set_layout = make_set_layout(device)?;
        let ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
            .size(size_of::<Constants>() as u32)];
        let layouts = [set_layout];
        // SAFETY: as above.
        let layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&layouts)
                    .push_constant_ranges(&ranges),
                None,
            )
        }
        .during("vkCreatePipelineLayout")?;
        let pipeline = make_pipeline(
            device,
            layout,
            format,
            include_bytes!(concat!(env!("OUT_DIR"), "/cells.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/cells.frag.spv")),
        )?;
        let frame_pipeline = make_pipeline(
            device,
            layout,
            format,
            include_bytes!(concat!(env!("OUT_DIR"), "/frame.vert.spv")),
            include_bytes!(concat!(env!("OUT_DIR"), "/frame.frag.spv")),
        )?;

        let (pool, sets) = make_sets(device, set_layout, frames)?;

        let (atlas, atlas_memory, atlas_view) = make_atlas(device, &memory)?;
        // Glyphs are drawn a texel to a pixel, so nothing is filtered.
        let info = vk::SamplerCreateInfo::default()
            .mag_filter(vk::Filter::NEAREST)
            .min_filter(vk::Filter::NEAREST)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .unnormalized_coordinates(false);
        // SAFETY: the device is live.
        let sampler = unsafe { device.create_sampler(&info, None) }.during("vkCreateSampler")?;
        let glyphs = make_buffer(
            device,
            &memory,
            GLYPHS * size_of::<GpuGlyph>() as u64,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )?;
        let quads = (0..frames)
            .map(|_| {
                make_buffer(
                    device,
                    &memory,
                    QUADS * size_of::<Quad>() as u64,
                    vk::BufferUsageFlags::STORAGE_BUFFER,
                )
            })
            .collect::<Result<Vec<_>, _>>()?;

        let renderer = Self {
            memory,
            set_layout,
            layout,
            pipeline,
            frame_pipeline,
            pool,
            sets,
            atlas,
            atlas_memory,
            atlas_view,
            sampler,
            atlas_ready: false,
            glyphs,
            glyphs_written: 0,
            generation: 0,
            entries: Vec::new(),
            mirrors: HashMap::new(),
            presented: None,
            reach: Reach::default(),
            uploads: Vec::new(),
            cells: (0..frames).map(|_| None).collect(),
            placed: vec![Vec::new(); frames],
            quads,
            staging: (0..frames).map(|_| None).collect(),
        };
        for frame in 0..frames {
            renderer.write_atlas_and_glyphs(device, frame);
            renderer.write_quads(device, frame);
        }
        Ok(renderer)
    }

    /// Copies what changed into frame `frame`'s buffers and records the frame into
    /// `commands`, drawing to `view`. The caller has waited for the frame's last use of
    /// its buffers to end.
    pub fn record(
        &mut self,
        device: &ash::Device,
        commands: vk::CommandBuffer,
        frame: usize,
        view: vk::ImageView,
        extent: vk::Extent2D,
        job: &mut Job,
    ) -> Result<(), GpuError> {
        self.copy_cells(device, frame, &mut job.panes)?;
        self.copy_glyphs(device)?;
        self.copy_quads(device, frame, &job.quads)?;
        let mut uploads = std::mem::take(&mut self.uploads);
        self.upload(device, commands, frame, &mut uploads)?;

        let attachments = [vk::RenderingAttachmentInfo::default()
            .image_view(view)
            .image_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: job.background,
                },
            })];
        let area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent,
        };
        let rendering = vk::RenderingInfo::default()
            .render_area(area)
            .layer_count(1)
            .color_attachments(&attachments);
        let viewport = vk::Viewport::default()
            .width(extent.width as f32)
            .height(extent.height as f32)
            .max_depth(1.0);
        let stages = vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT;
        // SAFETY: the command buffer is recording, and every handle is this device's.
        unsafe {
            device.cmd_begin_rendering(commands, &rendering);
            device.cmd_set_viewport(commands, 0, &[viewport]);
            device.cmd_set_scissor(commands, 0, &[area]);
            device.cmd_bind_descriptor_sets(
                commands,
                vk::PipelineBindPoint::GRAPHICS,
                self.layout,
                0,
                &[self.sets[frame]],
                &[],
            );
            let draw_quads = |quads: Range<usize>| {
                if quads.is_empty() {
                    return;
                }
                device.cmd_bind_pipeline(
                    commands,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.frame_pipeline,
                );
                device.cmd_push_constants(
                    commands,
                    self.layout,
                    stages,
                    0,
                    bytes_of(&job.constants),
                );
                device.cmd_draw(commands, 6, quads.len() as u32, 0, quads.start as u32);
            };
            let under = job.under.min(job.quads.len());
            draw_quads(0..under);
            device.cmd_bind_pipeline(commands, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
            for pane in &job.panes {
                let cells = (pane.columns * pane.drawn) as u32;
                if cells == 0 {
                    continue;
                }
                let off_its_place = pane.drawn == pane.lines;
                device.cmd_set_scissor(
                    commands,
                    0,
                    &[if off_its_place { pane.area } else { area }],
                );
                for pass in 0..2 {
                    let constants = Constants {
                        pass,
                        ..pane.constants
                    };
                    device.cmd_push_constants(
                        commands,
                        self.layout,
                        stages,
                        0,
                        bytes_of(&constants),
                    );
                    device.cmd_draw(commands, 6, cells, 0, pane.constants.first);
                }
            }
            device.cmd_set_scissor(commands, 0, &[area]);
            draw_quads(under..job.quads.len());
            device.cmd_end_rendering(commands);
        }
        Ok(())
    }

    /// Takes in what `job` brings, whether or not it is drawn: the glyphs and the panes'
    /// rows, which later frames build on.
    ///
    /// # Errors
    ///
    /// When the device is lost.
    pub fn take(&mut self, device: &ash::Device, job: &mut Job) -> Result<(), GpuError> {
        if job.generation != self.generation {
            // Frames in flight sample the old glyphs, which the new ones overwrite.
            // SAFETY: the device is live.
            unsafe { device.device_wait_idle() }.during("vkDeviceWaitIdle")?;
            self.generation = job.generation;
            self.glyphs_written = 0;
            self.entries.clear();
            self.uploads.clear();
        }
        for entry in &job.entries {
            self.reach.take_in(entry);
        }
        self.entries.append(&mut job.entries);
        self.uploads.append(&mut job.uploads);
        self.take_in(&mut job.panes);
        Ok(())
    }

    /// Destroys everything; the device is idle.
    pub fn destroy(&mut self, device: &ash::Device) {
        for buffer in self.cells.drain(..).chain(self.staging.drain(..)).flatten() {
            destroy_buffer(device, &buffer);
        }
        for buffer in self.quads.drain(..) {
            destroy_buffer(device, &buffer);
        }
        destroy_buffer(device, &self.glyphs);
        // SAFETY: the caller made the device idle; these are its objects, destroyed once.
        unsafe {
            device.destroy_sampler(self.sampler, None);
            device.destroy_image_view(self.atlas_view, None);
            device.destroy_image(self.atlas, None);
            device.free_memory(self.atlas_memory, None);
            device.destroy_descriptor_pool(self.pool, None);
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline(self.frame_pipeline, None);
            device.destroy_pipeline_layout(self.layout, None);
            device.destroy_descriptor_set_layout(self.set_layout, None);
        }
    }
}

pub(crate) fn memory_type(
    memory: &vk::PhysicalDeviceMemoryProperties,
    allowed: u32,
    wanted: vk::MemoryPropertyFlags,
) -> Option<u32> {
    (0..memory.memory_type_count).find(|&index| {
        allowed & (1 << index) != 0
            && memory.memory_types[index as usize]
                .property_flags
                .contains(wanted)
    })
}

/// A buffer of `size` bytes the CPU writes or reads through a mapping that stays.
pub(crate) fn make_buffer(
    device: &ash::Device,
    memory: &vk::PhysicalDeviceMemoryProperties,
    size: u64,
    usage: vk::BufferUsageFlags,
) -> Result<Buffer, GpuError> {
    let info = vk::BufferCreateInfo::default()
        .size(size)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    // SAFETY: the device is live.
    let handle = unsafe { device.create_buffer(&info, None) }.during("vkCreateBuffer")?;
    // SAFETY: the buffer was just made by this device.
    let requirements = unsafe { device.get_buffer_memory_requirements(handle) };
    let Some(kind) = memory_type(
        memory,
        requirements.memory_type_bits,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    ) else {
        // SAFETY: nothing else has the buffer.
        unsafe { device.destroy_buffer(handle, None) };
        return Err(GpuError::NoDevice);
    };
    let info = vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(kind);
    // SAFETY: as above; the memory is bound and mapped once, here.
    unsafe {
        let memory = device
            .allocate_memory(&info, None)
            .during("vkAllocateMemory")?;
        device
            .bind_buffer_memory(handle, memory, 0)
            .during("vkBindBufferMemory")?;
        let mapped = device
            .map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
            .during("vkMapMemory")?
            .cast::<u8>();
        Ok(Buffer {
            handle,
            memory,
            mapped,
            size,
        })
    }
}

pub(crate) fn destroy_buffer(device: &ash::Device, buffer: &Buffer) {
    // SAFETY: the GPU is done with the buffer, which nothing else holds; freeing the
    // memory unmaps it.
    unsafe {
        device.destroy_buffer(buffer.handle, None);
        device.free_memory(buffer.memory, None);
    }
}
