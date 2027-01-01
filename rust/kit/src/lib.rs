//! The shared kit of the Duck Shop apps. An app is a value that implements [`App`]; `kit::app!(make)` gives it the
//! entry the device's side (host/host.c) calls, and on a computer a run by a script of keys that saves pictures.
pub mod draw;
pub mod gallery;
pub mod img;
pub mod list;
pub mod text;
pub mod ui;
pub mod play;
mod read;
pub mod words;
#[cfg(target_arch = "aarch64")]
mod device;
#[cfg(not(target_arch = "aarch64"))]
mod sim;
#[cfg(target_arch = "aarch64")]
use device as sys;
#[cfg(not(target_arch = "aarch64"))]
use sim as sys;

pub use draw::*;
pub use gallery::Gallery;
pub use img::{Fit, Img, Loader};
pub use list::List;
pub use ui::*;
pub use play::*;
pub use read::*;
pub use words::*;

/// No-break space: between a number and its unit.
pub const NB: &str = "\u{a0}";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum K {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Start,
    Select,
    L1,
    R1,
    L2,
    R2,
    Menu,
}

pub trait App {
    /// A key went down (or repeats: only the four directions and L1/R1/L2/R2 do).
    fn key(&mut self, g: &mut G, k: K);
    fn draw(&mut self, g: &mut G);
    /// Called about 60 times a second; true: draw again.
    fn tick(&mut self, _g: &mut G) -> bool {
        false
    }
}

/// The card. On a computer: $NX_CARD.
pub fn card() -> std::path::PathBuf {
    std::env::var_os("NX_CARD").map(Into::into).unwrap_or_else(|| "/mnt/SDCARD".into())
}
pub fn shared() -> std::path::PathBuf {
    card().join(".userdata/shared")
}

pub fn run(make: impl FnOnce(&mut G) -> Box<dyn App>) -> i32 {
    let mut g = G::new();
    sys::first(&mut g);
    let mut app = make(&mut g);
    sys::run(&mut g, app.as_mut());
    0
}

/// The firmware's keyboard. None: cancelled.
pub fn keyboard(title: &str, initial: &str) -> Option<String> {
    sys::keyboard(title, initial)
}
pub fn stay_awake(on: bool) {
    sys::stay_awake(on)
}

#[macro_export]
macro_rules! app {
    ($make:expr) => {
        $crate::app!($make, || -1);
    };
    // the second one runs before there is a screen; a number from 0 up ends the program with it
    ($make:expr, $early:expr) => {
        #[no_mangle]
        pub extern "C" fn app_early() -> i32 {
            $early()
        }
        #[no_mangle]
        pub extern "C" fn app_main() -> i32 {
            $crate::run(|g| Box::new($make(g)))
        }
    };
}
