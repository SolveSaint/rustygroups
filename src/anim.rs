//! The movement between open and rolled up, seen and hidden.
//!
//! The steps follow the screen: a thread waits for each new picture (`DwmFlush`) and posts one message for it. A timer would tick
//! every 15.6 ms at best and beat against a 60 Hz screen. The thread lives only while something moves.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::*;

const TIME: Duration = Duration::from_millis(220);

/// What a zone shares with its thread.
#[derive(Default)]
struct Link {
    /// Which movement the thread belongs to: a newer one, or 0 at rest, ends it.
    run: AtomicU32,
    /// A step is posted and not yet drawn. A slow drawing then skips steps instead of falling behind.
    posted: AtomicBool,
}

/// Starts and ends gently.
fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
    }
}

pub struct Motion {
    now: [f32; 2],
    from: [f32; 2],
    to: [f32; 2],
    start: Option<Instant>,
    next: u32,
    link: Arc<Link>,
}

impl Drop for Motion {
    fn drop(&mut self) {
        self.link.run.store(0, Ordering::Relaxed);
    }
}

impl Motion {
    pub fn new() -> Motion {
        Motion { now: [1.0; 2], from: [1.0; 2], to: [1.0; 2], start: None, next: 0, link: Default::default() }
    }
    /// The posted step has arrived.
    pub fn taken(&self) {
        self.link.posted.store(false, Ordering::Relaxed);
    }
    /// 0: rolled up to the title, 1: the whole height.
    pub fn open(&self) -> f32 {
        self.now[0]
    }
    /// 0: hidden, 1: seen.
    pub fn seen(&self) -> f32 {
        self.now[1]
    }
    /// Sets off for a new state, from wherever a movement under way has got to.
    pub fn aim(&mut self, open: f32, seen: f32, hwnd: HWND, msg: u32) {
        if self.to == [open, seen] {
            return;
        }
        (self.from, self.to) = (self.now, [open, seen]);
        // Windows' own "animation effects" switch
        let mut wanted = BOOL(1);
        unsafe {
            let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut wanted as *mut _ as *mut _), Default::default());
        }
        if !wanted.as_bool() {
            self.now = self.to;
            self.start = None;
            self.link.run.store(0, Ordering::Relaxed);
            return;
        }
        self.start = Some(Instant::now());
        self.next = self.next.wrapping_add(1).max(1);
        let (run, hwnd) = (self.next, hwnd.0 as isize);
        self.link.run.store(run, Ordering::Relaxed);
        let link = self.link.clone();
        std::thread::spawn(move || {
            while link.run.load(Ordering::Relaxed) == run {
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(Duration::from_millis(15));
                }
                if !link.posted.swap(true, Ordering::Relaxed) && unsafe { PostMessageW(HWND(hwnd as *mut _), msg, WPARAM(0), LPARAM(0)) }.is_err() {
                    // the window is gone
                    break;
                }
            }
        });
    }
    /// Moves on to where it should be by now; false when nothing moves.
    pub fn step(&mut self) -> bool {
        let Some(s) = self.start else { return false };
        self.at(s.elapsed().as_secs_f32() / TIME.as_secs_f32());
        true
    }
    fn at(&mut self, t: f32) {
        if t >= 1.0 {
            self.now = self.to;
            self.start = None;
            self.link.run.store(0, Ordering::Relaxed);
        } else {
            let k = ease(t);
            for i in 0..2 {
                self.now[i] = self.from[i] + (self.to[i] - self.from[i]) * k;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_moves_one_way_gently_and_ends_exactly() {
        assert_eq!((ease(0.0), ease(1.0)), (0.0, 1.0));
        let v: Vec<f32> = (0..=20).map(|i| ease(i as f32 / 20.0)).collect();
        assert!(v.windows(2).all(|w| w[1] >= w[0]));
        assert!(v[1] < 0.01 && v[19] > 0.99, "no jerk at either end");
    }

    #[test]
    fn a_movement_turned_round_goes_on_from_where_it_was() {
        let mut m = Motion::new();
        m.to = [0.0, 1.0];
        m.at(0.5);
        assert_eq!((m.open(), m.seen()), (0.5, 1.0));
        (m.from, m.to) = (m.now, [1.0, 1.0]);
        m.at(0.0);
        assert_eq!(m.open(), 0.5);
        m.at(1.0);
        assert_eq!(m.open(), 1.0);
    }
}
