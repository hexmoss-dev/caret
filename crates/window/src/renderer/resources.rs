//! Vulkan pipelines, atlas texture, descriptor sets, and per-frame buffer uploads.

#![expect(unsafe_code, reason = "Vulkan is only reached through ash's raw calls")]

use std::io::Cursor;

use ash::vk;

use super::{Buffer, Constants, PaneJob, Quad, Renderer, destroy_buffer, make_buffer, memory_type};
use crate::atlas::{self, GpuGlyph, Upload};
use crate::gpu::{During, GpuError};
use crate::grid::GpuCell;

impl Renderer {
    /// Copies the rows frame `frame`'s cells lack, one pane after another; all of them
    /// into a buffer just made or once the panes moved in it.
    pub(super) fn copy_cells(
        &mut self,
        device: &ash::Device,
        frame: usize,
        panes: &mut [PaneJob],
    ) -> Result<(), GpuError> {
        let mut total = 0;
        let mut same_layout = self.placed[frame].len() == panes.len();
        for (index, pane) in panes.iter_mut().enumerate() {
            pane.constants.first = total as u32;
            let entry = (pane.terminal, total, pane.columns, pane.lines);
            if same_layout && self.placed[frame][index] != entry {
                same_layout = false;
            }
            total += pane.columns * pane.lines;
        }
        if !same_layout {
            self.placed[frame].clear();
            let mut first = 0;
            for pane in panes.iter() {
                self.placed[frame].push((pane.terminal, first, pane.columns, pane.lines));
                first += pane.columns * pane.lines;
            }
        }
        let needed = (total.max(1) * size_of::<GpuCell>()) as u64;
        let fresh = self.cells[frame]
            .as_ref()
            .is_none_or(|buffer| buffer.size < needed);
        if fresh {
            if let Some(old) = self.cells[frame].take() {
                destroy_buffer(device, &old);
            }
            // Room to grow, so that widening the window a little does not make it again.
            let buffer = make_buffer(
                device,
                &self.memory,
                needed + needed / 2,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            self.cells[frame] = Some(buffer);
            self.write_cells(device, frame);
        }
        let moved = fresh || !same_layout;
        let Some(buffer) = self.cells[frame].as_ref() else {
            return Ok(());
        };
        for &(terminal, first, columns, lines) in &self.placed[frame] {
            let Some(mirror) = self.mirrors.get_mut(&terminal) else {
                continue;
            };
            let stale = &mut mirror.stale[frame];
            for line in (0..lines).filter(|&line| moved || stale[line]) {
                let row = &mirror.cells[line * columns..(line + 1) * columns];
                // SAFETY: the buffer is mapped and holds every pane's cells; the GPU is
                // done with this frame's copy.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        row.as_ptr().cast::<u8>(),
                        buffer
                            .mapped
                            .add((first + line * columns) * size_of::<GpuCell>()),
                        size_of_val(row),
                    );
                }
            }
            stale.fill(false);
        }
        Ok(())
    }

    /// Copies the window's frame into frame `frame`'s quads, in a larger buffer if they
    /// outgrow it.
    pub(super) fn copy_quads(
        &mut self,
        device: &ash::Device,
        frame: usize,
        quads: &[Quad],
    ) -> Result<(), GpuError> {
        let needed = size_of_val(quads) as u64;
        if needed > self.quads[frame].size {
            let larger = make_buffer(
                device,
                &self.memory,
                needed * 2,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            destroy_buffer(device, &std::mem::replace(&mut self.quads[frame], larger));
            self.write_quads(device, frame);
        }
        // SAFETY: the buffer is mapped and large enough, and the GPU is done with this
        // frame's.
        unsafe {
            std::ptr::copy_nonoverlapping(
                quads.as_ptr().cast::<u8>(),
                self.quads[frame].mapped,
                size_of_val(quads),
            );
        }
        Ok(())
    }

    /// Appends the atlas entries made since the last frame to the table, which every
    /// frame shares: an entry is written before any cell refers to it.
    pub(super) fn copy_glyphs(&mut self, device: &ash::Device) -> Result<(), GpuError> {
        let entries = &self.entries;
        let needed = size_of_val(entries) as u64;
        if needed > self.glyphs.size {
            // Frames in flight read the table, so it is replaced only once they are done.
            // SAFETY: the device is live.
            unsafe { device.device_wait_idle() }.during("vkDeviceWaitIdle")?;
            let larger = make_buffer(
                device,
                &self.memory,
                needed * 2,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?;
            destroy_buffer(device, &std::mem::replace(&mut self.glyphs, larger));
            self.glyphs_written = 0;
            for frame in 0..self.sets.len() {
                self.write_atlas_and_glyphs(device, frame);
            }
        }
        let new = &entries[self.glyphs_written..];
        // SAFETY: the buffer is mapped and large enough; the GPU reads only entries
        // already written, none of which is written again.
        unsafe {
            std::ptr::copy_nonoverlapping(
                new.as_ptr().cast::<u8>(),
                self.glyphs
                    .mapped
                    .add(self.glyphs_written * size_of::<GpuGlyph>()),
                size_of_val(new),
            );
        }
        self.glyphs_written = entries.len();
        Ok(())
    }

    /// Records copies of the glyphs rasterised since the last frame into the atlas.
    pub(super) fn upload(
        &mut self,
        device: &ash::Device,
        commands: vk::CommandBuffer,
        frame: usize,
        uploads: &mut Vec<Upload>,
    ) -> Result<(), GpuError> {
        let range = vk::ImageSubresourceRange::default()
            .aspect_mask(vk::ImageAspectFlags::COLOR)
            .level_count(1)
            .layer_count(1);
        if !self.atlas_ready {
            let barrier = [vk::ImageMemoryBarrier2::default()
                .dst_stage_mask(vk::PipelineStageFlags2::COPY)
                .dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::GENERAL)
                .image(self.atlas)
                .subresource_range(range)];
            // SAFETY: the command buffer is recording.
            unsafe {
                device.cmd_pipeline_barrier2(
                    commands,
                    &vk::DependencyInfo::default().image_memory_barriers(&barrier),
                );
            }
            self.atlas_ready = true;
        }
        if uploads.is_empty() {
            return Ok(());
        }
        let needed: u64 = uploads
            .iter()
            .map(|upload| upload.pixels.len() as u64)
            .sum();
        if self.staging[frame]
            .as_ref()
            .is_none_or(|buffer| buffer.size < needed)
        {
            if let Some(old) = self.staging[frame].take() {
                destroy_buffer(device, &old);
            }
            self.staging[frame] = Some(make_buffer(
                device,
                &self.memory,
                needed.max(1 << 20),
                vk::BufferUsageFlags::TRANSFER_SRC,
            )?);
        }
        let Some(staging) = self.staging[frame].as_ref() else {
            return Ok(());
        };
        let regions = stage(staging, uploads);
        // Earlier frames may still sample the atlas; the copies only touch texels none of
        // them uses, but the barriers keep the accesses ordered all the same.
        let before = [vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags2::SHADER_SAMPLED_READ)
            .dst_stage_mask(vk::PipelineStageFlags2::COPY)
            .dst_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::GENERAL)
            .image(self.atlas)
            .subresource_range(range)];
        let after = [vk::ImageMemoryBarrier2::default()
            .src_stage_mask(vk::PipelineStageFlags2::COPY)
            .src_access_mask(vk::AccessFlags2::TRANSFER_WRITE)
            .dst_stage_mask(vk::PipelineStageFlags2::FRAGMENT_SHADER)
            .dst_access_mask(vk::AccessFlags2::SHADER_SAMPLED_READ)
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::GENERAL)
            .image(self.atlas)
            .subresource_range(range)];
        // SAFETY: the command buffer is recording; the regions lie in the staging
        // buffer and the atlas.
        unsafe {
            device.cmd_pipeline_barrier2(
                commands,
                &vk::DependencyInfo::default().image_memory_barriers(&before),
            );
            device.cmd_copy_buffer_to_image(
                commands,
                staging.handle,
                self.atlas,
                vk::ImageLayout::GENERAL,
                &regions,
            );
            device.cmd_pipeline_barrier2(
                commands,
                &vk::DependencyInfo::default().image_memory_barriers(&after),
            );
        }
        Ok(())
    }

    pub(super) fn write_atlas_and_glyphs(&self, device: &ash::Device, frame: usize) {
        let images = [vk::DescriptorImageInfo::default()
            .sampler(self.sampler)
            .image_view(self.atlas_view)
            .image_layout(vk::ImageLayout::GENERAL)];
        let glyphs = [vk::DescriptorBufferInfo::default()
            .buffer(self.glyphs.handle)
            .range(vk::WHOLE_SIZE)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(self.sets[frame])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .image_info(&images),
            vk::WriteDescriptorSet::default()
                .dst_set(self.sets[frame])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&glyphs),
        ];
        // SAFETY: the set is not in use: its frame is done, or none has been drawn.
        unsafe { device.update_descriptor_sets(&writes, &[]) };
    }

    fn write_cells(&self, device: &ash::Device, frame: usize) {
        let Some(cells) = self.cells[frame].as_ref() else {
            return;
        };
        let buffers = [vk::DescriptorBufferInfo::default()
            .buffer(cells.handle)
            .range(vk::WHOLE_SIZE)];
        let writes = [vk::WriteDescriptorSet::default()
            .dst_set(self.sets[frame])
            .dst_binding(2)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&buffers)];
        // SAFETY: as above.
        unsafe { device.update_descriptor_sets(&writes, &[]) };
    }

    pub(super) fn write_quads(&self, device: &ash::Device, frame: usize) {
        let buffers = [vk::DescriptorBufferInfo::default()
            .buffer(self.quads[frame].handle)
            .range(vk::WHOLE_SIZE)];
        let writes = [vk::WriteDescriptorSet::default()
            .dst_set(self.sets[frame])
            .dst_binding(3)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&buffers)];
        // SAFETY: as above.
        unsafe { device.update_descriptor_sets(&writes, &[]) };
    }
}

pub(super) fn bytes_of(constants: &Constants) -> &[u8] {
    // SAFETY: `Constants` is plain 32-bit fields with no padding.
    unsafe {
        std::slice::from_raw_parts(
            std::ptr::from_ref(constants).cast::<u8>(),
            size_of::<Constants>(),
        )
    }
}

pub(super) fn make_pipeline(
    device: &ash::Device,
    layout: vk::PipelineLayout,
    format: vk::Format,
    vertex: &[u8],
    fragment: &[u8],
) -> Result<vk::Pipeline, GpuError> {
    let module = |spirv: &[u8]| -> Result<vk::ShaderModule, GpuError> {
        let code = ash::util::read_spv(&mut Cursor::new(spirv)).map_err(|_| GpuError::Shader)?;
        // SAFETY: the code is SPIR-V glslc made, read into aligned words.
        unsafe {
            device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&code), None)
        }
        .during("vkCreateShaderModule")
    };
    let vertex = module(vertex)?;
    let fragment = module(fragment)?;
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(vertex)
            .name(c"main"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(fragment)
            .name(c"main"),
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
    let assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let rasterization = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    // Premultiplied colour over what is below.
    let blend = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::ONE)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blending = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend);
    let dynamic = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic = vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic);
    let formats = [format];
    let mut rendering =
        vk::PipelineRenderingCreateInfo::default().color_attachment_formats(&formats);
    let info = vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&assembly)
        .viewport_state(&viewport)
        .rasterization_state(&rasterization)
        .multisample_state(&multisample)
        .color_blend_state(&blending)
        .dynamic_state(&dynamic)
        .layout(layout)
        .push_next(&mut rendering);
    // SAFETY: the infos and the modules live through the call.
    let made =
        unsafe { device.create_graphics_pipelines(vk::PipelineCache::null(), &[info], None) };
    // SAFETY: the pipeline keeps what it needs of the modules.
    unsafe {
        device.destroy_shader_module(vertex, None);
        device.destroy_shader_module(fragment, None);
    }
    let pipelines = made.map_err(|(_, result)| GpuError::Call {
        call: "vkCreateGraphicsPipelines",
        result,
    })?;
    Ok(pipelines[0])
}

pub(super) fn make_atlas(
    device: &ash::Device,
    memory: &vk::PhysicalDeviceMemoryProperties,
) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView), GpuError> {
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .extent(vk::Extent3D {
            width: atlas::SIZE,
            height: atlas::SIZE,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    // SAFETY: the device is live.
    let image = unsafe { device.create_image(&info, None) }.during("vkCreateImage")?;
    // SAFETY: the image was just made by this device.
    let requirements = unsafe { device.get_image_memory_requirements(image) };
    let kind = memory_type(
        memory,
        requirements.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    )
    .or_else(|| {
        memory_type(
            memory,
            requirements.memory_type_bits,
            vk::MemoryPropertyFlags::empty(),
        )
    })
    .ok_or(GpuError::NoDevice)?;
    let info = vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(kind);
    // SAFETY: the memory is allocated for this image and bound to it once.
    let memory = unsafe {
        let memory = device
            .allocate_memory(&info, None)
            .during("vkAllocateMemory")?;
        device
            .bind_image_memory(image, memory, 0)
            .during("vkBindImageMemory")?;
        memory
    };
    let info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .subresource_range(
            vk::ImageSubresourceRange::default()
                .aspect_mask(vk::ImageAspectFlags::COLOR)
                .level_count(1)
                .layer_count(1),
        );
    // SAFETY: the image is bound to memory.
    let view = unsafe { device.create_image_view(&info, None) }.during("vkCreateImageView")?;
    Ok((image, memory, view))
}

/// The bindings every draw reads: the atlas, its entries, the cells and the frame's quads.
pub(super) fn make_set_layout(device: &ash::Device) -> Result<vk::DescriptorSetLayout, GpuError> {
    let bindings = [
        vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        vk::DescriptorSetLayoutBinding::default()
            .binding(1)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
        vk::DescriptorSetLayoutBinding::default()
            .binding(2)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
        vk::DescriptorSetLayoutBinding::default()
            .binding(3)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
    ];
    // SAFETY: the device is live and the infos live through the calls below.
    unsafe {
        device.create_descriptor_set_layout(
            &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
            None,
        )
    }
    .during("vkCreateDescriptorSetLayout")
}

/// A descriptor set for each of `frames` frames, from a pool of their own.
pub(super) fn make_sets(
    device: &ash::Device,
    set_layout: vk::DescriptorSetLayout,
    frames: usize,
) -> Result<(vk::DescriptorPool, Vec<vk::DescriptorSet>), GpuError> {
    let count = frames as u32;
    let sizes = [
        vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(count),
        vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(3 * count),
    ];
    // SAFETY: the device is live and the infos live through the call.
    let pool = unsafe {
        device.create_descriptor_pool(
            &vk::DescriptorPoolCreateInfo::default()
                .max_sets(count)
                .pool_sizes(&sizes),
            None,
        )
    }
    .during("vkCreateDescriptorPool")?;
    let layouts = vec![set_layout; frames];
    // SAFETY: the pool has room for one set per frame.
    let sets = unsafe {
        device.allocate_descriptor_sets(
            &vk::DescriptorSetAllocateInfo::default()
                .descriptor_pool(pool)
                .set_layouts(&layouts),
        )
    }
    .during("vkAllocateDescriptorSets")?;
    Ok((pool, sets))
}

/// Copies `uploads` into `staging`, emptying it, and says where each goes in the atlas.
fn stage(staging: &Buffer, uploads: &mut Vec<atlas::Upload>) -> Vec<vk::BufferImageCopy> {
    let mut regions = Vec::with_capacity(uploads.len());
    let mut offset = 0u64;
    for upload in uploads.drain(..) {
        // SAFETY: the staging buffer is mapped, holds every upload, and the GPU is
        // done with this frame's.
        unsafe {
            std::ptr::copy_nonoverlapping(
                upload.pixels.as_ptr(),
                staging.mapped.add(offset as usize),
                upload.pixels.len(),
            );
        }
        regions.push(
            vk::BufferImageCopy::default()
                .buffer_offset(offset)
                .image_subresource(
                    vk::ImageSubresourceLayers::default()
                        .aspect_mask(vk::ImageAspectFlags::COLOR)
                        .layer_count(1),
                )
                .image_offset(vk::Offset3D {
                    x: upload.x as i32,
                    y: upload.y as i32,
                    z: 0,
                })
                .image_extent(vk::Extent3D {
                    width: upload.width,
                    height: upload.height,
                    depth: 1,
                }),
        );
        offset += upload.pixels.len() as u64;
    }
    regions
}
