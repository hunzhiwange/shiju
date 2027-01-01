use super::{State, model::Model};
use iced::{Rectangle, wgpu, widget::shader};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug)]
pub(super) struct Frame {
    peer: bool,
    pose: [[f32; 4]; 3],
    slot: AtomicUsize,
}

impl Frame {
    pub(super) fn new(peer: bool, state: &State, bounds: Rectangle) -> Self {
        let width = bounds.width.max(1.);
        let height = bounds.height.max(1.);
        let scale = (width / if peer { 0.51 } else { 0.58 }).min(height * 0.93);
        let time = state.time + if peer { 0. } else { 1.7 };
        let elapsed = state.reaction.map_or(0., |start| state.time - start);
        let reaction = (elapsed * std::f32::consts::PI / 1.6).sin();
        let wave = if peer { 0.21 * reaction * (elapsed * 14.).sin() } else { 0. };
        let nod = if peer { 0. } else { 0.16 * reaction * (elapsed * 8.).sin() };
        let [x, y] = state.gaze;
        let pose = [
            [2. * scale / width, 2. * scale / height, state.yaw, if peer { 1. } else { 0. }],
            [x * 0.24, y * 0.14 + nod, wave, (time * 1.9).sin()],
            [(time * 1.13).sin() * 0.012, (1. - (time % 4.3 - 2.).abs() / 0.13).max(0.), 0., 0.],
        ];
        Self { peer, pose, slot: AtomicUsize::new(0) }
    }
}

pub(super) struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    models: [Option<Model>; 2],
    poses: Vec<wgpu::Buffer>,
    used: usize,
    depth: Option<wgpu::TextureView>,
}

const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth16Unorm;

impl shader::Pipeline for Pipeline {
    fn trim(&mut self) {
        self.poses.truncate(self.used);
        if self.used == 0 {
            self.depth = None;
            self.models = [None, None];
        }
        self.used = 0;
    }

    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::include_wgsl!("actor.wgsl"));
        let descriptor = wgpu::RenderPipelineDescriptor {
            label: Some("QQ actors"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[
                    wgpu::VertexBufferLayout {
                        array_stride: 12,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x3],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: 12,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![1 => Float32x3],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: 8,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &wgpu::vertex_attr_array![2 => Float32x2],
                    },
                    wgpu::VertexBufferLayout {
                        array_stride: size_of::<[[f32; 4]; 3]>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4],
                    },
                ],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(if format.is_srgb() { "fs_linear" } else { "fs_display" }),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: true,
                depth_compare: wgpu::CompareFunction::Less,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview: None,
            cache: None,
        };
        Self {
            pipeline: device.create_render_pipeline(&descriptor),
            models: [None, None],
            depth: None,
            poses: Vec::new(),
            used: 0,
        }
    }
}

impl shader::Primitive for Frame {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _: &Rectangle,
        viewport: &shader::Viewport,
    ) {
        // Iced prepares all visible instances before drawing any of them.
        let slot = pipeline.used;
        self.slot.store(slot, Ordering::Relaxed);
        pipeline.used += 1;
        pipeline.models[self.peer as usize].get_or_insert_with(|| {
            Model::upload(device, queue, &pipeline.pipeline.get_bind_group_layout(0), self.peer)
        });
        let bytes: &[u8] = bytemuck::cast_slice(&self.pose);
        if slot == pipeline.poses.len() {
            pipeline.poses.push(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("QQ pose"),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        queue.write_buffer(&pipeline.poses[slot], 0, bytes);
        let size = wgpu::Extent3d {
            width: viewport.physical_width(),
            height: viewport.physical_height(),
            depth_or_array_layers: 1,
        };
        if pipeline.depth.as_ref().is_none_or(|view| view.texture().size() != size) {
            pipeline.depth = Some(
                device
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("QQ depth"),
                        size,
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: DEPTH,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                    })
                    .create_view(&Default::default()),
            );
        }
    }

    fn render(
        &self,
        pipeline: &Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        let Some(depth) = &pipeline.depth else { return };
        let buffer = &pipeline.poses[self.slot.load(Ordering::Relaxed)];
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("QQ actor"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                stencil_ops: None,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            ..Default::default()
        });
        pass.set_viewport(
            clip.x as f32,
            clip.y as f32,
            clip.width as f32,
            clip.height as f32,
            0.,
            1.,
        );
        pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
        pass.set_pipeline(&pipeline.pipeline);
        let Some(model) = &pipeline.models[self.peer as usize] else { return };
        pass.set_bind_group(0, &model.material, &[]);
        pass.set_vertex_buffer(0, model.positions.slice(..));
        pass.set_vertex_buffer(1, model.normals.slice(..));
        pass.set_vertex_buffer(2, model.uvs.slice(..));
        pass.set_vertex_buffer(3, buffer.slice(..));
        pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..model.count, 0, 0..1);
    }
}
