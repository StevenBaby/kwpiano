//! wgpu backends per platform: DX12 on Windows.

pub const WGPU_BACKENDS: eframe::wgpu::Backends = eframe::wgpu::Backends::DX12;

pub const fn wgpu_backend_name() -> &'static str {
    "DX12"
}
