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

fn top_alpha_job(top_alpha: f32, upload: bool) -> Job {
    use ash::vk;

    use crate::grid::{GpuCell, HAS_BACKGROUND};
    use crate::renderer::PaneJob;

    let red_cell = GpuCell {
        glyph: 0,
        fg: 0xffffff,
        bg: 0xff0000,
        underline: 0,
        flags: HAS_BACKGROUND,
    };
    let constants = Constants {
        viewport_width: 16.0,
        viewport_height: 16.0,
        cell_width: 16,
        cell_height: 8,
        origin_x: 0,
        origin_y: 0,
        columns: 1,
        top_clip_y: 8.0,
        top_alpha,
        ..Constants::default()
    };
    Job {
        panes: vec![PaneJob {
            terminal: 1,
            columns: 1,
            lines: 3,
            drawn: 2,
            area: vk::Rect2D {
                offset: vk::Offset2D { x: 0, y: 0 },
                extent: vk::Extent2D {
                    width: 16,
                    height: 16,
                },
            },
            moving: false,
            row_lines: if upload { vec![0, 1] } else { Vec::new() },
            row_cells: if upload {
                vec![red_cell, red_cell]
            } else {
                Vec::new()
            },
            constants,
        }],
        generation: 0,
        entries: Vec::new(),
        uploads: Vec::new(),
        constants,
        quads: Vec::new(),
        under: 0,
        background: [0.0; 4],
    }
}

#[test]
#[ignore = "needs a Vulkan device"]
fn cells_frag_top_alpha_scales_only_above_top_clip_y_and_damages_top_band() {
    let mut gpu = SharedGpu::start(None, &[], false).expect("a device");
    assert!(gpu.resize(16, 16).expect("the images").is_empty());

    let drawn0 = gpu
        .draw(0, &mut top_alpha_job(0.0, true))
        .expect("draw 0")
        .expect("frame 0");
    let px0 = drawn0.pixels.expect("pixels 0");
    assert_eq!(
        &px0.bytes[4 * (2 * 16 + 4)..4 * (2 * 16 + 4) + 4],
        &[0, 0, 0, 0],
        "y < top_clip_y at alpha 0.0"
    );
    assert_eq!(
        &px0.bytes[4 * (12 * 16 + 4)..4 * (12 * 16 + 4) + 4],
        &[0, 0, 255, 255],
        "y >= top_clip_y untouched at alpha 0.0"
    );

    let drawn1 = gpu
        .draw(0, &mut top_alpha_job(0.5, false))
        .expect("draw 1")
        .expect("frame 1");
    let changes1 = drawn1.changes.expect("incremental top-band damage");
    assert_eq!(changes1.len(), 1);
    assert_eq!(
        (
            changes1[0].offset.x,
            changes1[0].offset.y,
            changes1[0].extent.width,
            changes1[0].extent.height
        ),
        (0, 0, 16, 8)
    );
    let px1 = drawn1.pixels.expect("pixels 1");
    let top1 = &px1.bytes[4 * (2 * 16 + 4)..4 * (2 * 16 + 4) + 4];
    assert!(
        (126..=129).contains(&top1[2])
            && (126..=129).contains(&top1[3])
            && top1[0] == 0
            && top1[1] == 0,
        "y < top_clip_y at alpha 0.5 expected ~[0,0,128,128], got {top1:?}"
    );
    assert_eq!(
        &px1.bytes[4 * (12 * 16 + 4)..4 * (12 * 16 + 4) + 4],
        &[0, 0, 255, 255],
        "y >= top_clip_y untouched at alpha 0.5"
    );

    assert!(
        gpu.draw(0, &mut top_alpha_job(0.5, false))
            .expect("draw 2")
            .is_none()
    );
}
