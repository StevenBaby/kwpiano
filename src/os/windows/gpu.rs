//! Hybrid-GPU preference markers.
//!
//! Ask hybrid-GPU Windows drivers to render this OpenGL app on the discrete
//! GPU. Intel Iris Xe's OpenGL driver has known windowed flicker/artifact bugs
//! on Windows 10/11; NVIDIA/AMD drivers do not. Ignored on single-GPU systems.

#[unsafe(no_mangle)]
pub static mut NvOptimusEnablement: u32 = 0;
#[unsafe(no_mangle)]
pub static mut AmdPowerXpressRequestHighPerformance: u32 = 0;

pub fn request_discrete_gpu() {
    unsafe {
        NvOptimusEnablement = 1;
        AmdPowerXpressRequestHighPerformance = 1;
    }
}
