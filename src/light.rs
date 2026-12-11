#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
pub struct LightUniform {
    pub position: [f32; 4],
    pub colour: [f32; 4], // 0..=1 [Red, Green, Blue, Strength]
}
