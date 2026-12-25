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
