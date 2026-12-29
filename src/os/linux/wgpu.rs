//! wgpu backends per platform: Vulkan first, GL (EGL) as the fallback when no
//! Vulkan ICD is usable.

pub const WGPU_BACKENDS: eframe::wgpu::Backends =
    eframe::wgpu::Backends::VULKAN.union(eframe::wgpu::Backends::GL);

pub const fn wgpu_backend_name() -> &'static str {
    "Vulkan"
}
