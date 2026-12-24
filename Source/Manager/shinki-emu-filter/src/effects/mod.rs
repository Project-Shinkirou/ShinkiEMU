//! GPU filter engine and effect implementations.
//!
//! The host owns the device, queue, ordered targets and presentation. Backends
//! record into the host encoder and cache only their own scratch resources.
//! The chain is replaced only after a candidate has been prepared successfully.

mod anime4k_original;
mod artcnn;
mod chain;
mod cugan;
mod classic;
mod compiler;
mod engine;
pub mod format4;
mod format4_gpu;
mod generator;
mod layout;
mod realesr_compact;

pub struct Lanczos3(classic::ClassicFilter);

impl Lanczos3 {
    pub fn new(device: &wgpu::Device) -> Self {
        Self(classic::ClassicFilter::new(
            device,
            classic::ClassicKind::Lanczos3,
        ))
    }

    pub fn encode(
        &mut self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        input: &wgpu::Texture,
        output: &wgpu::Texture,
    ) -> Result<(), FilterError> {
        self.0.encode(device, encoder, input, output, None)
    }
}
pub use engine::{FilterEngine, FilterError, FilterTargets, PreparedFilter, gpu_checked};
pub fn encode_lanczos3(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    input: &wgpu::Texture,
    output: &wgpu::Texture,
) -> Result<(), FilterError> {
    classic::ClassicFilter::new(device, classic::ClassicKind::Lanczos3)
        .encode(device, encoder, input, output, None)
}

pub use engine::FilterOptions;
