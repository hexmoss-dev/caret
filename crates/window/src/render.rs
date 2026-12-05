//! The window's render thread: it draws each frame the window hands it into an image it
//! shares with the compositor, or reads it back where the device cannot share, while the
//! window's thread goes on taking input, and the window's thread puts the frames on
//! screen as they come.

use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::sync::mpsc::{self, TryRecvError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ash::vk;
use meridian_toolkit::{
    ColorEncoding, DamageRect, Dmabuf, DmabufPlane, FrameError, FrameSink, FrameSlot,
};
use rustix::event::{PollFd, PollFlags};

use crate::gpu::shared::{Drawn, Exported, IMAGES, SharedGpu};
use crate::renderer::Job;
use crate::told;

/// A frame to draw, `width` by `height` device pixels, and how long the window took to
/// make it, for the timings.
pub struct Target {
    pub width: u32,
    pub height: u32,
    pub built: Duration,
}

/// What the render thread tells the window.
pub enum Rendered {
    /// The images frames are drawn into from now on.
    Images {
        generation: u32,
        images: Vec<Exported>,
    },
    /// A frame is drawn into one of them.
    Frame { generation: u32, drawn: Drawn },
    /// The frame would look as the last one did.
    Unchanged,
    /// The compositor is done with an image.
    Released { generation: u32, image: usize },
    /// Drawing failed, and nothing more will be.
    Failed(String),
}

enum Work {
    Draw(Box<(Job, Target)>),
    Released { generation: u32, image: usize },
}

pub struct RenderThread {
    work: Option<mpsc::Sender<Work>>,
    /// Wakes the thread while it waits for an image: work came, or the window is closing.
    wake: UnixStream,
    thread: Option<JoinHandle<()>>,
}

impl RenderThread {
    /// Starts drawing with `gpu`, telling `rendered` of each frame, its images numbered
    /// from after `generation`.
    ///
    /// # Errors
    ///
    /// When the thread or its wake-up socket cannot be made.
    pub fn spawn(
        gpu: SharedGpu,
        rendered: told::Sender<Rendered>,
        generation: u32,
    ) -> io::Result<Self> {
        let (work, taken) = mpsc::channel();
        let (wake, woken) = UnixStream::pair()?;
        // A full socket already holds a wake-up.
        wake.set_nonblocking(true)?;
        woken.set_nonblocking(true)?;
        let thread = std::thread::Builder::new()
            .name("render".to_owned())
            .spawn(move || render(gpu, generation, &taken, &woken, &rendered))?;
        Ok(Self {
            work: Some(work),
            wake,
            thread: Some(thread),
        })
    }

    /// Hands a frame over, to be drawn once an image is free.
    pub fn draw(&self, job: Job, target: Target) {
        self.send(Work::Draw(Box::new((job, target))));
    }

    fn send(&self, work: Work) {
        if let Some(sender) = &self.work
            && sender.send(work).is_ok()
        {
            let _ = (&self.wake).write(&[1]);
        }
    }

    /// What tells the thread, from any thread, that the compositor is done with an
    /// image.
    pub fn releaser(&self) -> Releaser {
        Releaser {
            work: self.work.clone(),
            wake: self.wake.try_clone().ok().map(Arc::new),
        }
    }

    /// Ends the thread, waiting for it to let go of the device.
    pub fn stop(&mut self) {
        self.work = None;
        let _ = (&self.wake).write(&[1]);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for RenderThread {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Tells the render thread that the compositor let go of an image.
#[derive(Clone)]
pub struct Releaser {
    work: Option<mpsc::Sender<Work>>,
    wake: Option<Arc<UnixStream>>,
}

impl Releaser {
    fn released(&self, generation: u32, image: usize) {
        if let (Some(work), Some(wake)) = (&self.work, &self.wake)
            && work.send(Work::Released { generation, image }).is_ok()
        {
            let _ = (&**wake).write(&[1]);
        }
    }
}

fn render(
    mut gpu: SharedGpu,
    mut generation: u32,
    work: &mpsc::Receiver<Work>,
    woken: &UnixStream,
    rendered: &told::Sender<Rendered>,
) {
    let mut free = [false; IMAGES];
    let mut next: Option<Box<(Job, Target)>> = None;
    loop {
        loop {
            let taken = if next.is_some() {
                match work.try_recv() {
                    Ok(taken) => taken,
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => return,
                }
            } else {
                match work.recv() {
                    Ok(taken) => taken,
                    Err(_) => return,
                }
            };
            match taken {
                Work::Draw(frame) => {
                    // Not drawn, but later frames build on its rows and glyphs.
                    if let Some(mut earlier) = next.replace(frame)
                        && let Err(error) = gpu.take(&mut earlier.0)
                    {
                        let _ = rendered.send(Rendered::Failed(error.to_string()));
                        return;
                    }
                }
                Work::Released {
                    generation: of,
                    image,
                } => {
                    if of == generation && image < IMAGES {
                        free[image] = true;
                    }
                }
            }
        }
        let Some(frame) = next.take() else {
            continue;
        };
        let (mut job, target) = *frame;
        if gpu.extent() != (target.width, target.height) {
            generation += 1;
            match gpu.resize(target.width, target.height) {
                Ok(images) => {
                    free = [true; IMAGES];
                    if rendered
                        .send(Rendered::Images { generation, images })
                        .is_err()
                    {
                        return;
                    }
                }
                Err(error) => {
                    let _ = rendered.send(Rendered::Failed(error.to_string()));
                    return;
                }
            }
        }
        let Some(image) = free.iter().position(|&free| free) else {
            next = Some(Box::new((job, target)));
            if !wait(woken) {
                return;
            }
            continue;
        };
        let started = Instant::now();
        let told = match gpu.draw(image, &mut job) {
            Ok(Some(drawn)) => {
                // A frame read back is copied out of its image, which nothing else reads.
                free[image] = drawn.pixels.is_some();
                Rendered::Frame { generation, drawn }
            }
            Ok(None) => Rendered::Unchanged,
            Err(error) => {
                let _ = rendered.send(Rendered::Failed(error.to_string()));
                return;
            }
        };
        if crate::timings::enabled() {
            crate::timings::frame(target.built, started.elapsed());
        }
        if rendered.send(told).is_err() {
            return;
        }
    }
}

/// Waits to be woken; false once the window is gone.
fn wait(woken: &UnixStream) -> bool {
    let mut fds = [PollFd::new(woken, PollFlags::IN)];
    if rustix::event::poll(&mut fds, None).is_err() {
        return true;
    }
    let mut drained = [0; 64];
    loop {
        match (&*woken).read(&mut drained) {
            Ok(0) => return false,
            Ok(_) => {}
            Err(_) => return true,
        }
    }
}

/// The window's side: the images the render thread shares, as the frame sink took them,
/// and which of them is on screen.
pub struct Presenter {
    pub sink: FrameSink,
    generation: u32,
    slots: Vec<FrameSlot>,
    /// The images' files, kept for as long as their slots are.
    files: Vec<OwnedFd>,
    size: (u32, u32),
    /// The image last put on screen.
    shown: Option<usize>,
}

/// What a frame put on screen means for the next one.
#[derive(Debug, PartialEq, Eq)]
pub enum Shown {
    /// The next frame can be handed over at once.
    Ready,
    /// The next waits for the image shown before this one to be let go of.
    Waits,
}

impl Presenter {
    pub fn new(sink: FrameSink) -> Self {
        Self {
            sink,
            generation: 0,
            slots: Vec::new(),
            files: Vec::new(),
            size: (0, 0),
            shown: None,
        }
    }

    /// Takes the images the render thread draws into from now on.
    ///
    /// # Errors
    ///
    /// When the compositor or the toolkit cannot take one.
    pub fn take_images(
        &mut self,
        generation: u32,
        images: Vec<Exported>,
    ) -> Result<(), meridian_toolkit::FrameError> {
        self.slots.clear();
        self.files.clear();
        self.shown = None;
        self.generation = generation;
        for image in images {
            let plane = DmabufPlane {
                fd: std::os::fd::AsFd::as_fd(&image.fd),
                offset: image.offset,
                stride: image.stride,
            };
            let slot = self.sink.import_dmabuf(Dmabuf {
                width: image.width,
                height: image.height,
                fourcc: image.fourcc,
                modifier: image.modifier,
                planes: &[plane],
                encoding: ColorEncoding::default(),
            })?;
            self.size = (image.width, image.height);
            self.slots.push(slot);
            self.files.push(image.fd);
        }
        Ok(())
    }

    /// Puts `drawn` on screen, the render thread told through `releaser` and the window
    /// through `rendered` once the compositor is done with it.
    ///
    /// # Errors
    ///
    /// When the frame sink cannot take it.
    pub fn present(
        &mut self,
        generation: u32,
        drawn: Drawn,
        releaser: &Releaser,
        rendered: &told::Sender<Rendered>,
    ) -> Result<Shown, meridian_toolkit::FrameError> {
        if generation != self.generation {
            return Ok(Shown::Ready);
        }
        if let Some(pixels) = &drawn.pixels {
            let damage = damage(drawn.changes.as_deref(), (pixels.width, pixels.height));
            let taken = self.sink.update_pixels_damaged(
                pixels.width,
                pixels.height,
                pixels.width * 4,
                &pixels.bytes,
                &damage,
            );
            return if taken {
                Ok(Shown::Ready)
            } else {
                Err(FrameError::Unsupported("the frame's pixels were not taken"))
            };
        }
        let Some(slot) = self.slots.get(drawn.image) else {
            return Ok(Shown::Ready);
        };
        let damage = damage(drawn.changes.as_deref(), self.size);
        let image = drawn.image;
        let releaser = releaser.clone();
        let rendered = rendered.clone();
        let released = Box::new(move || {
            releaser.released(generation, image);
            let _ = rendered.send(Rendered::Released { generation, image });
        });
        self.sink
            .present(slot, &damage, drawn.fence, Some(released))?;
        let before = self.shown.replace(image);
        Ok(if before.is_some() {
            Shown::Waits
        } else {
            Shown::Ready
        })
    }

    /// The images' number, which a render thread started on a new device numbers its own
    /// after.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Whether the compositor letting go of `image` lets the next frame be handed over:
    /// it was on screen until the last frame replaced it.
    pub fn released(&self, generation: u32, image: usize) -> bool {
        generation == self.generation && self.shown != Some(image)
    }
}

/// What a frame `size` large changes on screen: its `changes`, or all of it.
fn damage(changes: Option<&[vk::RectLayerKHR]>, size: (u32, u32)) -> Vec<DamageRect> {
    match changes {
        Some(changes) => changes
            .iter()
            .map(|rect| DamageRect {
                x: rect.offset.x,
                y: rect.offset.y,
                width: rect.extent.width as i32,
                height: rect.extent.height as i32,
            })
            .collect(),
        None => vec![DamageRect {
            x: 0,
            y: 0,
            width: size.0 as i32,
            height: size.1 as i32,
        }],
    }
}
