//! A channel from other threads into the window's loop: what is sent there wakes the loop,
//! which hands it on in the order it came.

use std::io;
use std::os::fd::{AsFd, OwnedFd};
use std::sync::{Arc, mpsc};

use rustix::event::{EventfdFlags, eventfd};

/// The sending end, for any thread.
pub struct Sender<T> {
    sent: mpsc::Sender<T>,
    wake: Arc<OwnedFd>,
}

impl<T> Clone for Sender<T> {
    fn clone(&self) -> Self {
        Self {
            sent: self.sent.clone(),
            wake: Arc::clone(&self.wake),
        }
    }
}

impl<T> Sender<T> {
    /// Sends `value`, failing once the receiving end is gone.
    ///
    /// # Errors
    ///
    /// When nothing takes what is sent any more, with the value.
    pub fn send(&self, value: T) -> Result<(), mpsc::SendError<T>> {
        self.sent.send(value)?;
        // A full counter already wakes the loop.
        let _ = rustix::io::write(&*self.wake, &1_u64.to_ne_bytes());
        Ok(())
    }
}

/// The receiving end, on the window's thread.
pub struct Receiver<T> {
    taken: mpsc::Receiver<T>,
    woken: OwnedFd,
}

/// A channel whose values reach the loop of the thread that calls [`Receiver::on`].
///
/// # Errors
///
/// When the system has no file to wake the loop with.
pub fn channel<T>() -> io::Result<(Sender<T>, Receiver<T>)> {
    let wake = eventfd(0, EventfdFlags::CLOEXEC | EventfdFlags::NONBLOCK)?;
    let woken = wake.try_clone()?;
    let (sent, taken) = mpsc::channel();
    Ok((
        Sender {
            sent,
            wake: Arc::new(wake),
        },
        Receiver { taken, woken },
    ))
}

impl<T: 'static> Receiver<T> {
    /// Hands each value to `take` on this thread's loop, as it comes, for as long as the
    /// source given is kept.
    ///
    /// # Errors
    ///
    /// When the loop cannot wait for the channel.
    pub fn on(self, mut take: impl FnMut(T) + 'static) -> io::Result<meridian_loop::Source> {
        let Self { taken, woken } = self;
        let waited = woken.as_fd().try_clone_to_owned()?;
        meridian_loop::readable(waited, move || {
            let mut counter = [0; 8];
            let _ = rustix::io::read(&woken, &mut counter);
            loop {
                match taken.try_recv() {
                    Ok(value) => take(value),
                    Err(mpsc::TryRecvError::Empty) => return true,
                    Err(mpsc::TryRecvError::Disconnected) => return false,
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    #[test]
    fn values_from_another_thread_come_in_order_on_the_loop() {
        let mut main_loop = meridian_loop::Loop::new().unwrap();
        let (sender, receiver) = super::channel().unwrap();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let kept = Rc::clone(&heard);
        let _source = receiver
            .on(move |value| kept.borrow_mut().push(value))
            .unwrap();
        std::thread::spawn(move || {
            for value in 0..100 {
                sender.send(value).unwrap();
            }
        });
        main_loop.turn_until(|| heard.borrow().len() == 100);
        assert_eq!(*heard.borrow(), (0..100).collect::<Vec<_>>());
    }
}
