use crate::{decode::Region, view::View};
use anyhow::{Context, Result, ensure};

use wgpu::*;

pub struct Gpu {
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    device: Device,
    queue: Queue,
    renderer: egui_wgpu::Renderer,
    render: ComputePipeline,
    mip: ComputePipeline,
    sampler: Sampler,
    params: Buffer,
    input: Option<Texture>,
    output: Option<(Texture, egui::TextureId)>,
    last: Option<(View, bool, Option<Region>)>,
    pub name: String,
}
fn bind<'a>(binding: u32, resource: BindingResource<'a>) -> BindGroupEntry<'a> {
    BindGroupEntry { binding, resource }
}
fn level(t: &Texture, n: u32) -> TextureView {
    t.create_view(&TextureViewDescriptor {
        base_mip_level: n,
        mip_level_count: Some(1),
        ..Default::default()
    })
}
fn dispatch(enc: &mut CommandEncoder, p: &ComputePipeline, b: &BindGroup, w: u32, h: u32) {
    let mut pass = enc.begin_compute_pass(&Default::default());
    pass.set_pipeline(p);
    pass.set_bind_group(0, b, &[]);
    pass.dispatch_workgroups(w.div_ceil(8), h.div_ceil(8), 1);
}
impl Gpu {
    pub fn watch(&self, notify: impl Fn(String) + Send + Sync + 'static) {
        let notify = std::sync::Arc::new(notify);
        let lost = notify.clone();
        self.device
            .set_device_lost_callback(move |_, message| lost(message));
        self.device
            .on_uncaptured_error(Box::new(move |err| notify(err.to_string())));
    }
    pub fn instance(backend: Backends) -> Instance {
        Instance::new(&InstanceDescriptor {
            backends: backend,
            ..Default::default()
        })
    }
    pub async fn new(instance: Instance, surface: Surface<'static>) -> Result<Self> {
        let adapter = instance
            .request_adapter(&RequestAdapterOptions {
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await?;
        let info = adapter.get_info();
        ensure!(info.device_type != DeviceType::Cpu, "Software adapter");
        let name = format!("{} · {:?}", info.name, info.backend);
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .context("找不到 GPU 顯示格式")?;
        if let Some(format) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| !f.is_srgb())
        {
            config.format = format
        }
        config.present_mode = PresentMode::AutoVsync;
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                memory_hints: MemoryHints::MemoryUsage,
                required_limits: Limits::default().using_resolution(adapter.limits()),
                ..Default::default()
            })
            .await?;
        device.push_error_scope(ErrorFilter::Validation);
        let shader = device.create_shader_module(include_wgsl!("filter.wgsl"));
        let pipeline = |entry| {
            device.create_compute_pipeline(&ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let render = pipeline("render");
        let mip = pipeline("mip");
        let params = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 48,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: FilterMode::Linear,
            ..Default::default()
        });
        let renderer = egui_wgpu::Renderer::new(&device, config.format, None, 1, false);
        if let Some(e) = device.pop_error_scope().await {
            anyhow::bail!("{e}")
        }
        Ok(Self {
            surface,
            config,
            device,
            queue,
            renderer,
            render,
            mip,
            sampler,
            params,
            input: None,
            output: None,
            last: None,
            name,
        })
    }
    fn texture(&self, w: u32, h: u32, levels: u32) -> Texture {
        self.device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8Unorm,
            usage: TextureUsages::TEXTURE_BINDING
                | TextureUsages::STORAGE_BINDING
                | TextureUsages::COPY_DST
                | TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }
    pub fn clear(&mut self) {
        self.input = None;
        self.last = None
    }
    pub fn upload(&mut self, img: &image::RgbaImage) -> Result<()> {
        let (w, h) = img.dimensions();
        ensure!(
            w.max(h) <= self.device.limits().max_texture_dimension_2d,
            "圖片超過 GPU 貼圖上限"
        );
        let levels = w.max(h).ilog2() + 1;
        let tex = self.texture(w, h, levels);
        // Bound the extra copy for premultiplication, including at 1:1 zoom.
        let stride = w as usize * 4;
        let rows = (2 * 1024 * 1024 / stride).max(1);
        let mut scratch = Vec::new();
        for (i, strip) in img.as_raw().chunks(stride * rows).enumerate() {
            let bytes = if strip.as_chunks::<4>().0.iter().all(|c| c[3] == 255) {
                strip
            } else {
                scratch.clear();
                scratch.extend_from_slice(strip);
                for c in scratch.as_chunks_mut::<4>().0 {
                    let a = c[3] as u16;
                    for x in &mut c[..3] {
                        *x = ((*x as u16 * a + 127) / 255) as u8
                    }
                }
                &scratch
            };
            let mut target = tex.as_image_copy();
            target.origin.y = (i * rows) as u32;
            self.queue.write_texture(
                target,
                bytes,
                TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: None,
                },
                Extent3d {
                    width: w,
                    height: (strip.len() / stride) as u32,
                    depth_or_array_layers: 1,
                },
            );
        }
        let mut enc = self.device.create_command_encoder(&Default::default());
        for i in 1..levels {
            let a = level(&tex, i - 1);
            let b = level(&tex, i);
            let group = self.device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.mip.get_bind_group_layout(0),
                entries: &[
                    bind(0, BindingResource::TextureView(&a)),
                    bind(1, BindingResource::TextureView(&b)),
                    bind(2, BindingResource::Sampler(&self.sampler)),
                ],
            });
            dispatch(
                &mut enc,
                &self.mip,
                &group,
                (w >> i).max(1),
                (h >> i).max(1),
            );
        }
        self.queue.submit([enc.finish()]);
        self.input = Some(tex);
        self.last = None;
        Ok(())
    }
    pub fn filter(&mut self, v: View, hq: bool, region: Option<Region>) -> Option<egui::TextureId> {
        let t = self.input.as_ref()?;
        let [w, h] = v.screen;
        if self
            .output
            .as_ref()
            .is_none_or(|(o, _)| o.width() != w || o.height() != h)
        {
            if let Some((_, id)) = self.output.take() {
                self.renderer.free_texture(&id)
            }
            let o = self.texture(w, h, 1);
            let id = self.renderer.register_native_texture(
                &self.device,
                &level(&o, 0),
                FilterMode::Nearest,
            );
            self.output = Some((o, id));
            self.last = None;
        }
        let (out, id) = self.output.as_ref().unwrap();
        if self.last != Some((v, hq, region)) {
            let [cx, cy] = v.center();
            let [iw, ih] = v.image;
            let r = region.unwrap_or(Region {
                x: 0,
                y: 0,
                w: iw,
                h: ih,
            });
            let data = [
                cx,
                cy,
                v.zoom,
                (v.turns | (u8::from(v.flips[0]) << 2) | (u8::from(v.flips[1]) << 3)) as f32,
                iw as f32,
                ih as f32,
                r.x as f32,
                r.y as f32,
                r.w as f32,
                r.h as f32,
                if v.pixel {
                    0.
                } else if hq {
                    2.
                } else {
                    1.
                },
                (t.mip_level_count() - 1) as f32,
            ];
            self.queue
                .write_buffer(&self.params, 0, bytemuck::cast_slice(&data));
            let a = t.create_view(&Default::default());
            let b = level(out, 0);
            let group = self.device.create_bind_group(&BindGroupDescriptor {
                label: None,
                layout: &self.render.get_bind_group_layout(0),
                entries: &[
                    bind(0, BindingResource::TextureView(&a)),
                    bind(1, BindingResource::TextureView(&b)),
                    bind(2, BindingResource::Sampler(&self.sampler)),
                    bind(3, self.params.as_entire_binding()),
                ],
            });
            let mut enc = self.device.create_command_encoder(&Default::default());
            dispatch(&mut enc, &self.render, &group, w, h);
            self.queue.submit([enc.finish()]);
            self.last = Some((v, hq, region));
        }
        Some(*id)
    }
    // Benchmark-only readback ensures that the compute pass has actually completed.
    pub fn sample(&self) -> Result<[u8; 4]> {
        let (out, _) = self.output.as_ref().context("No texture")?;
        let readback = self.device.create_buffer(&BufferDescriptor {
            label: None,
            size: 4,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut source = out.as_image_copy();
        source.origin = Origin3d {
            x: out.width() / 2,
            y: out.height() / 2,
            z: 0,
        };
        encoder.copy_texture_to_buffer(
            source,
            TexelCopyBufferInfo {
                buffer: &readback,
                layout: TexelCopyBufferLayout::default(),
            },
            Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device.poll(PollType::Wait)?;
        rx.recv()??;
        let bytes = readback.slice(..).get_mapped_range();
        Ok(bytes[..4].try_into()?)
    }
    pub fn present(
        &mut self,
        ctx: &egui::Context,
        mut result: egui::FullOutput,
        size: [u32; 2],
    ) -> Result<()> {
        let [w, h] = size;
        if self.config.width != w
            || self.config.height != h
            || self.output.is_none() && w == 1 && h == 1
        {
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
        }
        for (id, delta) in &result.textures_delta.set {
            self.renderer
                .update_texture(&self.device, &self.queue, *id, delta)
        }
        let frame = match self.surface.get_current_texture() {
            Ok(f) => f,
            Err(SurfaceError::Lost | SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                self.surface.get_current_texture()?
            }
            Err(SurfaceError::Timeout) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let view = frame.texture.create_view(&Default::default());
        let desc = egui_wgpu::ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point: result.pixels_per_point,
        };
        let jobs = ctx.tessellate(std::mem::take(&mut result.shapes), result.pixels_per_point);
        let mut enc = self.device.create_command_encoder(&Default::default());
        let cmds = self
            .renderer
            .update_buffers(&self.device, &self.queue, &mut enc, &jobs, &desc);
        {
            let pass = enc.begin_render_pass(&RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            self.renderer
                .render(&mut pass.forget_lifetime(), &jobs, &desc);
        }
        self.queue.submit(cmds.into_iter().chain([enc.finish()]));
        frame.present();
        for id in result.textures_delta.free {
            self.renderer.free_texture(&id)
        }
        Ok(())
    }
}
