//! Incompressible dye simulation with CPU and portable WebGPU backends.
#[cfg(feature = "terminal")]
pub mod action;
pub mod fluid;
#[cfg(feature = "terminal")]
pub mod form;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod parameters;
#[cfg(feature = "terminal")]
mod raster;
#[cfg(feature = "terminal")]
pub mod reducer;
#[cfg(feature = "terminal")]
mod simulation;
#[cfg(feature = "terminal")]
pub mod state;
#[cfg(feature = "terminal")]
pub mod ui;

#[cfg(all(test, feature = "terminal"))]
mod tests;
