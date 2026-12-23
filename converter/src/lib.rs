//! Turns the game's code straight into x86-64 code, with no compiler, so that the console can do it
//! itself. `sb4_recomp` finds the functions; [`translate()`] writes their code; [`Loaded`] makes it run.

pub mod asm;
mod load;
mod translate;
pub use load::Loaded;
pub use translate::{Image, Need, Stats, translate};
