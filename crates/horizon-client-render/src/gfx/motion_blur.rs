//! Fenrir's motion blur: after the world, the hand and the post effects, before the tone curve
//! and the HUD, the frame mixes with a blend of the frames before it, kept in a half-float history
//! (docs/hdr-passes.md: light above 1 stays, gamma light blends as stored). The game sets how
//! much stays each frame ([`Renderer::set_motion_blur`]); 0 turns it off and lets the textures go.

const HISTORY: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

struct Targets {
    size: [u32; 2],
    format: wgpu::TextureFormat,
    /// The frame copied out, to read while drawing onto it.
    frame: wgpu::Texture,
    frame_view: wgpu::TextureView,
    /// Two blends: last frame's and this one's, taking turns.
    history: [wgpu::TextureView; 2],
    current: usize,
    /// The last blend holds a picture of this size (not after a gap or a resize).
    valid: bool,
}

pub(super) struct MotionBlur {
    layout: wgpu::BindGroupLayout,
    blend: wgpu::RenderPipeline,
    show: Vec<(wgpu::TextureFormat, wgpu::RenderPipeline)>,
    pipeline_layout: wgpu::PipelineLayout,
    shader: wgpu::ShaderModule,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    targets: Option<Targets>,
    /// This frame's (keep, sharp centre).
    pub(super) settings: (f32, f32),
}

impl MotionBlur {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Motion blur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("motion_blur.wgsl").into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Motion blur bindings"),
            entries: &[
                texture(0),
                texture(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Motion blur"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let blend = pipeline(device, &pipeline_layout, &shader, "fs_blend", HISTORY);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Motion blur"),
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Motion blur"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            layout,
            blend,
            show: Vec::new(),
            pipeline_layout,
            shader,
            sampler,
            uniform,
            targets: None,
            settings: (0.0, 0.0),
        }
    }

    /// Blurs `target` (the frame, which can be copied from), when it is on.
    pub(super) fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        target_view: &wgpu::TextureView,
        view_format: wgpu::TextureFormat,
    ) {
        let (keep, centre) = self.settings;
        if keep <= 0.0 {
            // Off: the history goes, and starts afresh when it comes back on.
            self.targets = None;
            return;
        }
        let usage = target.usage();
        if !usage.contains(wgpu::TextureUsages::COPY_SRC) {
            return;
        }
        let size = [target.width(), target.height()];
        // The copy keeps the frame's bytes, read through a view of the frame view's format, so an
        // sRGB view decodes and encodes them alike on the way through.
        let format = view_format;
        if target.format().remove_srgb_suffix() != format.remove_srgb_suffix() {
            return;
        }
        if self
            .targets
            .as_ref()
            .is_none_or(|t| t.size != size || t.format != format)
        {
            self.targets = Some(make_targets(device, size, target.format(), format));
        }
        if !self.show.iter().any(|(f, _)| *f == format) {
            let show = pipeline(
                device,
                &self.pipeline_layout,
                &self.shader,
                "fs_show",
                format,
            );
            self.show.push((format, show));
        }
        let Some(t) = self.targets.as_mut() else {
            return;
        };
        let keep = if t.valid { keep } else { 0.0 };
        let aspect = size[0] as f32 / size[1].max(1) as f32;
        let mut bytes = [0u8; 16];
        for (i, v) in [keep, centre, aspect, 0.0].iter().enumerate() {
            bytes[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        queue.write_buffer(&self.uniform, 0, &bytes);
        encoder.copy_texture_to_texture(
            target.as_image_copy(),
            t.frame.as_image_copy(),
            wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
        );
        let (before, after) = (t.current, 1 - t.current);
        let group = |a: &wgpu::TextureView, b: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("Motion blur"),
                layout: &self.layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: self.uniform.as_entire_binding(),
                    },
                ],
            })
        };
        let blend_group = group(&t.frame_view, &t.history[before]);
        let show_group = group(&t.frame_view, &t.history[after]);
        let mut pass_onto = |view: &wgpu::TextureView,
                             pipeline: &wgpu::RenderPipeline,
                             bind: &wgpu::BindGroup,
                             label: &str| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some(label),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        };
        pass_onto(
            &t.history[after],
            &self.blend,
            &blend_group,
            "Motion blur blend",
        );
        let show = &self
            .show
            .iter()
            .find(|(f, _)| *f == format)
            .expect("made above")
            .1;
        pass_onto(target_view, show, &show_group, "Motion blur show");
        t.current = after;
        t.valid = true;
    }
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_quad"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn make_targets(
    device: &wgpu::Device,
    size: [u32; 2],
    stored: wgpu::TextureFormat,
    format: wgpu::TextureFormat,
) -> Targets {
    let views = [format];
    let texture = |label, stored: wgpu::TextureFormat, usage, views: &[wgpu::TextureFormat]| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0].max(1),
                height: size[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: stored,
            usage,
            view_formats: views,
        })
    };
    use wgpu::TextureUsages as U;
    let frame = texture(
        "Motion blur frame",
        stored,
        U::COPY_DST | U::TEXTURE_BINDING,
        if stored == format { &[] } else { &views },
    );
    let history = [0, 1].map(|_| {
        texture(
            "Motion blur history",
            HISTORY,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING,
            &[],
        )
        .create_view(&Default::default())
    });
    Targets {
        size,
        format,
        frame_view: frame.create_view(&wgpu::TextureViewDescriptor {
            format: Some(format),
            ..Default::default()
        }),
        frame,
        history,
        current: 0,
        valid: false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_shader_validates() {
        let module = naga::front::wgsl::parse_str(include_str!("motion_blur.wgsl")).unwrap();
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }
}
