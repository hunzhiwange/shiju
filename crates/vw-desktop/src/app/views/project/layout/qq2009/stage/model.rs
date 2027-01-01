use iced::wgpu::{self, util::DeviceExt};

pub(super) struct Model {
    pub positions: wgpu::Buffer,
    pub normals: wgpu::Buffer,
    pub uvs: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub count: u32,
    pub material: wgpu::BindGroup,
}

impl Model {
    pub fn upload(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        peer: bool,
    ) -> Self {
        // The original filenames are reversed. The waving girl is the peer.
        let glb: &[u8] =
            if peer { include_bytes!("qq-boy.glb") } else { include_bytes!("qq-girl.glb") };
        // Both embedded Tripo exports have one primitive, tightly packed float
        // attributes, u32 indices and a JPEG base color in buffer view 5.
        let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json: serde_json::Value =
            serde_json::from_slice(&glb[20..20 + json_len]).expect("embedded QQ GLB JSON");
        let bin = &glb[28 + json_len..];
        let view = |index: usize| {
            let entry = &json["bufferViews"][index];
            let start = entry["byteOffset"].as_u64().unwrap_or(0) as usize;
            let len = entry["byteLength"].as_u64().expect("QQ buffer view length") as usize;
            &bin[start..start + len]
        };
        let (positions, normals, uvs, indices, jpeg) =
            (view(0), view(1), view(2), view(3), view(5));
        let pixels = image::load_from_memory_with_format(jpeg, image::ImageFormat::Jpeg)
            .expect("embedded QQ base color JPEG")
            .into_rgba8();
        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("QQ base color"),
                size: wgpu::Extent3d {
                    width: pixels.width(),
                    height: pixels.height(),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            pixels.as_raw(),
        );
        let view = texture.create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            min_filter: wgpu::FilterMode::Linear,
            mag_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let material = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("QQ material"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let buffer = |usage, contents| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("QQ actor mesh"),
                usage,
                contents,
            })
        };
        Self {
            positions: buffer(wgpu::BufferUsages::VERTEX, positions),
            normals: buffer(wgpu::BufferUsages::VERTEX, normals),
            uvs: buffer(wgpu::BufferUsages::VERTEX, uvs),
            indices: buffer(wgpu::BufferUsages::INDEX, indices),
            count: (indices.len() / 4) as u32,
            material,
        }
    }
}
