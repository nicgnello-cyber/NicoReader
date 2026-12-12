//! Il video sulla scheda video: i piani del fotogramma (Y, U, V) diventano
//! tre texture, e un programma (WGSL) li porta in RGB pixel per pixel, con la
//! matrice e la gamma di valori giuste, ingrandendo o rimpicciolendo con il
//! filtro bilineare. Il fotogramma sta al centro, con le sue proporzioni, su
//! fondo nero (le bande sopra e sotto, o ai lati).
//!
//! Sopra gli 8 bit (HDR, HEVC Main 10) i valori stanno in 16 bit: se la scheda
//! ha le texture a 16 bit (quasi tutte) vanno cosi' come sono, se no si
//! riducono a 8 bit qui. Con U e V alternati in un piano solo (NV12 e P010,
//! dalla decodifica sulla scheda) il secondo piano e' una texture a due
//! canali, e il terzo non serve.
//!
//! Sopra il video, i sottotitoli a immagini (Blu-ray, DVD, TV): texture RGBA
//! con la trasparenza, al loro posto sulla tela del video (che si allarga e
//! si sposta con lui).

use bytemuck::{Pod, Zeroable};
use fumetto_render::wgpu;

use crate::fotogramma::{Color, Matrix, Picture};
use crate::sottotitoli::Bitmap;

const SHADER: &str = r#"
struct Params {
    // dove va il video, in pixel: x, y, larghezza, altezza
    rect: vec4<f32>,
    // la misura del bersaglio, in pixel
    canvas: vec4<f32>,
    // da (Y, U, V, 1) a R, G e B
    r: vec4<f32>,
    g: vec4<f32>,
    b: vec4<f32>,
    // x: 1 se U e V stanno alternati nel secondo piano
    mode: vec4<f32>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var tex_y: texture_2d<f32>;
@group(0) @binding(3) var tex_u: texture_2d<f32>;
@group(0) @binding(4) var tex_v: texture_2d<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let px = p.rect.xy + corner * p.rect.zw;
    var o: Out;
    o.pos = vec4<f32>(px.x / p.canvas.x * 2.0 - 1.0, 1.0 - px.y / p.canvas.y * 2.0, 0.0, 1.0);
    o.uv = corner;
    return o;
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    let uv = textureSample(tex_u, smp, i.uv);
    let v = select(textureSample(tex_v, smp, i.uv).r, uv.g, p.mode.x > 0.5);
    let yuv = vec4<f32>(textureSample(tex_y, smp, i.uv).r, uv.r, v, 1.0);
    let rgb = vec3<f32>(dot(p.r, yuv), dot(p.g, yuv), dot(p.b, yuv));
    return vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
"#;

/// Le immagini dei sottotitoli: un rettangolo con la sua texture, sopra.
const IMAGE_SHADER: &str = r#"
struct Params {
    // dove va l'immagine, in pixel: x, y, larghezza, altezza
    rect: vec4<f32>,
    canvas: vec4<f32>,
};

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var tex: texture_2d<f32>;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let corner = vec2<f32>(f32(i & 1u), f32(i >> 1u));
    let px = p.rect.xy + corner * p.rect.zw;
    var o: Out;
    o.pos = vec4<f32>(px.x / p.canvas.x * 2.0 - 1.0, 1.0 - px.y / p.canvas.y * 2.0, 0.0, 1.0);
    o.uv = corner;
    return o;
}

@fragment
fn fs(i: Out) -> @location(0) vec4<f32> {
    return textureSample(tex, smp, i.uv);
}
"#;

/// Dove va un'immagine dei sottotitoli: posta su `canvas` (la tela del
/// video) in `[x, y, w, h]`, sul video disegnato in `video`.
pub fn image_rect([x, y, w, h]: [f32; 4], canvas: (u32, u32), video: [f32; 4]) -> [f32; 4] {
    let (sx, sy) = (video[2] / canvas.0.max(1) as f32, video[3] / canvas.1.max(1) as f32);
    [video[0] + x * sx, video[1] + y * sy, w * sx, h * sy]
}

/// Un'immagine dei sottotitoli sulla scheda video.
struct Image {
    bind: wgpu::BindGroup,
    params: wgpu::Buffer,
    /// Dove sta sulla tela, e la tela.
    rect: [f32; 4],
    canvas: (u32, u32),
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ImageParams {
    rect: [f32; 4],
    canvas: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    rect: [f32; 4],
    canvas: [f32; 4],
    rows: [[f32; 4]; 3],
    mode: [f32; 4],
}

/// La matrice affine da (Y, U, V, 1) campionati (valori fra 0 e 1, come li
/// legge la texture) a R, G, B. `sixteen`: i valori stanno in texture a 16
/// bit, spostati in su di `shift` bit (letti come v·2^shift / 65535).
/// `gray`: un piano solo.
pub fn yuv_to_rgb(color: Color, sixteen: bool, shift: u8, gray: bool) -> [[f32; 4]; 3] {
    let bits = color.bits as i32;
    let max = ((1i64 << bits) - 1) as f64;
    // la texture da' v·2^shift / 65535 (o v / 255): si torna a v / max
    let scale = if sixteen { 65535.0 / (max * (1u32 << shift) as f64) } else { 1.0 };
    let unit = (1i64 << (bits - 8)) as f64 / max;
    let (y0, ys, c0, cs) = if color.full {
        (0.0, 1.0, 128.0 * unit, 1.0)
    } else {
        (16.0 * unit, 255.0 / 219.0 * 255.0 * unit, 128.0 * unit, 255.0 / 224.0 * 255.0 * unit)
    };
    // la scala dei valori limitati e' rispetto a 255 passi: ricondotta alla
    // profondita' (per 8 bit unit = 1/255, e ys = 255/219)
    let (ys, cs) = if color.full { (ys, cs) } else { (ys / (255.0 * unit), cs / (255.0 * unit)) };
    let (kr, kb) = match color.matrix {
        Matrix::Bt601 => (0.299, 0.114),
        Matrix::Bt709 => (0.2126, 0.0722),
        Matrix::Bt2020 => (0.2627, 0.0593),
    };
    let kg = 1.0 - kr - kb;
    // R = Y + a Cr; G = Y - b Cb - c Cr; B = Y + d Cb
    let (a, d) = (2.0 * (1.0 - kr), 2.0 * (1.0 - kb));
    let (b, c) = (d * kb / kg, a * kr / kg);
    let (cb, cr) = if gray { (0.0, 0.0) } else { (1.0, 1.0) };
    // Y' = (y·scale - y0)·ys, Cb = (u·scale - c0)·cs: righe in (y, u, v, 1)
    let row = |ku: f64, kv: f64| {
        let (u, v) = (ku * cb, kv * cr);
        let off = -y0 * ys - (u + v) * c0 * cs;
        [(scale * ys) as f32, (u * scale * cs) as f32, (v * scale * cs) as f32, off as f32]
    };
    [row(0.0, a), row(-b, -c), row(d, 0.0)]
}

/// Dove va il video in `area`, con le sue proporzioni, al centro.
pub fn fit(aspect: f64, [x, y, w, h]: [f32; 4]) -> [f32; 4] {
    if aspect <= 0.0 || w <= 0.0 || h <= 0.0 {
        return [x, y, w, h];
    }
    let (vw, vh) =
        if (w as f64 / h as f64) > aspect { ((h as f64 * aspect) as f32, h) } else { (w, (w as f64 / aspect) as f32) };
    [(x + (w - vw) / 2.0).round(), (y + (h - vh) / 2.0).round(), vw.round(), vh.round()]
}

/// Misure e formato delle texture: larghezza, altezza, di quanto sono piu'
/// piccoli i colori, quanti piani, a 16 bit.
type Key = (u32, u32, (u8, u8), usize, bool);

/// Le tre texture del fotogramma, per misura e formato.
struct Planes {
    textures: [wgpu::Texture; 3],
    bind: wgpu::BindGroup,
    key: Key,
}

pub struct Screen {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    image_pipeline: wgpu::RenderPipeline,
    image_layout: wgpu::BindGroupLayout,
    images: Vec<Image>,
    params: wgpu::Buffer,
    planes: Option<Planes>,
    /// Le texture a 16 bit ci sono.
    sixteen: bool,
    /// Le proporzioni, i colori e i piani dell'ultimo fotogramma.
    aspect: f64,
    rows: [[f32; 4]; 3],
    interleaved: bool,
}

impl Screen {
    /// Per disegnare su un bersaglio in `format`.
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Screen {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("video"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let texture = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("video"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                texture(2),
                texture(3),
                texture(4),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("video"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("video"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("video"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("video"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sixteen = device.features().contains(wgpu::Features::TEXTURE_FORMAT_16BIT_NORM);
        let (image_pipeline, image_layout) = image_pipeline(device, format);
        Screen {
            pipeline,
            layout,
            sampler,
            image_pipeline,
            image_layout,
            images: Vec::new(),
            params,
            planes: None,
            sixteen,
            aspect: 0.0,
            rows: [[0.0; 4]; 3],
            interleaved: false,
        }
    }

    /// C'e' un fotogramma da disegnare.
    pub fn has_picture(&self) -> bool {
        self.planes.is_some()
    }

    /// Dimentica il fotogramma (un altro video, o nessuno).
    pub fn clear(&mut self) {
        self.planes = None;
        self.images.clear();
    }

    /// Le immagini dei sottotitoli da mostrare sopra il video (nessuna: via
    /// quelle di prima).
    pub fn set_images(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, bitmaps: &[&Bitmap]) {
        self.images = bitmaps
            .iter()
            .filter(|b| b.width > 0 && b.height > 0 && b.rgba.len() == (b.width * b.height * 4) as usize)
            .map(|b| {
                let size = wgpu::Extent3d { width: b.width, height: b.height, depth_or_array_layers: 1 };
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("sottotitolo"),
                    size,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                write(queue, &texture, &b.rgba, b.width * 4, size);
                let params = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("sottotitolo"),
                    size: std::mem::size_of::<ImageParams>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let view = texture.create_view(&Default::default());
                let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("sottotitolo"),
                    layout: &self.image_layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: params.as_entire_binding() },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                        wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view) },
                    ],
                });
                let rect = [b.x as f32, b.y as f32, b.width as f32, b.height as f32];
                Image { bind, params, rect, canvas: b.canvas }
            })
            .collect();
    }

    /// Carica il fotogramma sulla scheda video.
    pub fn upload(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, pic: &Picture) {
        let wide = pic.bytes == 2 && self.sixteen;
        let key = (pic.width, pic.height, pic.chroma_shift, pic.planes, wide);
        if self.planes.as_ref().is_none_or(|p| p.key != key) {
            self.planes = Some(self.make_planes(device, pic, wide, key));
        }
        let Some(planes) = &self.planes else { return };
        for (i, texture) in planes.textures.iter().enumerate().take(pic.planes) {
            let plane = pic.plane(i);
            let size = wgpu::Extent3d { width: plane.width, height: plane.height, depth_or_array_layers: 1 };
            let samples = (plane.width * plane.components as u32) as usize;
            if pic.bytes == 2 && !wide {
                // senza texture a 16 bit: si scende a 8 bit
                let shift = (pic.color.bits + pic.shift).saturating_sub(8);
                let mut row8 = Vec::with_capacity(samples * plane.height as usize);
                for row in plane.data.chunks(plane.stride).take(plane.height as usize) {
                    let (values, _) = row.as_chunks::<2>();
                    row8.extend(values.iter().take(samples).map(|v| (u16::from_le_bytes(*v) >> shift).min(255) as u8));
                }
                write(queue, texture, &row8, samples as u32, size);
            } else {
                write(queue, texture, plane.data, plane.stride as u32, size);
            }
        }
        let color = if pic.bytes == 2 && !wide { Color { bits: 8, ..pic.color } } else { pic.color };
        self.rows = yuv_to_rgb(color, wide, pic.shift, pic.planes == 1);
        self.aspect = pic.aspect;
        self.interleaved = pic.interleaved();
    }

    fn make_planes(&self, device: &wgpu::Device, pic: &Picture, wide: bool, key: Key) -> Planes {
        let (one, two) = if wide {
            (wgpu::TextureFormat::R16Unorm, wgpu::TextureFormat::Rg16Unorm)
        } else {
            (wgpu::TextureFormat::R8Unorm, wgpu::TextureFormat::Rg8Unorm)
        };
        let make = |w: u32, h: u32, format: wgpu::TextureFormat| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some("piano"),
                size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            })
        };
        let (cw, ch) = (pic.width.div_ceil(1 << pic.chroma_shift.0), pic.height.div_ceil(1 << pic.chroma_shift.1));
        // in bianco e nero U e V non servono: piccole, e la matrice le
        // ignora; alternati, la terza non serve
        let textures = match pic.planes {
            1 => [make(pic.width, pic.height, one), make(1, 1, one), make(1, 1, one)],
            2 => [make(pic.width, pic.height, one), make(cw, ch, two), make(1, 1, one)],
            _ => [make(pic.width, pic.height, one), make(cw, ch, one), make(cw, ch, one)],
        };
        let views: Vec<_> = textures.iter().map(|t| t.create_view(&Default::default())).collect();
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("video"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&views[0]) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&views[1]) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&views[2]) },
            ],
        });
        Planes { textures, bind, key }
    }

    /// Pulisce il bersaglio di nero e ci disegna il fotogramma, al centro di
    /// `area` (in pixel) con le sue proporzioni.
    pub fn draw(
        &self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, size: (u32, u32),
        area: [f32; 4],
    ) {
        let params = Params {
            rect: fit(self.aspect, area),
            canvas: [size.0 as f32, size.1 as f32, 0.0, 0.0],
            rows: self.rows,
            mode: [if self.interleaved { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("video"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        if let Some(planes) = &self.planes {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &planes.bind, &[]);
            pass.draw(0..4, 0..1);
        }
        // i sottotitoli a immagini, sopra, al loro posto sul video
        for image in &self.images {
            let rect = image_rect(image.rect, image.canvas, params.rect);
            let p = ImageParams { rect, canvas: params.canvas };
            queue.write_buffer(&image.params, 0, bytemuck::bytes_of(&p));
            pass.set_pipeline(&self.image_pipeline);
            pass.set_bind_group(0, &image.bind, &[]);
            pass.draw(0..4, 0..1);
        }
    }
}

/// Il programma delle immagini dei sottotitoli: con la trasparenza (alfa
/// non premoltiplicata).
fn image_pipeline(device: &wgpu::Device, format: wgpu::TextureFormat) -> (wgpu::RenderPipeline, wgpu::BindGroupLayout) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("sottotitoli"),
        source: wgpu::ShaderSource::Wgsl(IMAGE_SHADER.into()),
    });
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("sottotitoli"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("sottotitoli"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sottotitoli"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    (pipeline, layout)
}

fn write(queue: &wgpu::Queue, texture: &wgpu::Texture, data: &[u8], bytes_per_row: u32, size: wgpu::Extent3d) {
    queue.write_texture(
        texture.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes_per_row), rows_per_image: None },
        size,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (Y, U, V) gia' normalizzati come li legge la texture -> RGB.
    fn apply(rows: [[f32; 4]; 3], y: f32, u: f32, v: f32) -> [f32; 3] {
        rows.map(|r| r[0] * y + r[1] * u + r[2] * v + r[3])
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.004)
    }

    #[test]
    fn i_colori_della_tv() {
        let tv = Color { matrix: Matrix::Bt709, full: false, bits: 8 };
        let rows = yuv_to_rgb(tv, false, 0, false);
        // nero e bianco della TV: 16 e 235, colori a 128
        assert!(close(apply(rows, 16.0 / 255.0, 0.5019, 0.5019), [0.0, 0.0, 0.0]));
        assert!(close(apply(rows, 235.0 / 255.0, 0.5019, 0.5019), [1.0, 1.0, 1.0]));
        // il rosso pieno in BT.709: Y 63, Cb 102, Cr 240
        assert!(close(apply(rows, 63.0 / 255.0, 102.0 / 255.0, 240.0 / 255.0), [1.0, 0.0, 0.0]));
        // a valori pieni lo 0 e il 255 sono nero e bianco
        let full = yuv_to_rgb(Color { full: true, ..tv }, false, 0, false);
        assert!(close(apply(full, 1.0, 128.0 / 255.0, 128.0 / 255.0), [1.0, 1.0, 1.0]));
        // in bianco e nero U e V non contano
        let gray = yuv_to_rgb(tv, false, 0, true);
        assert!(close(apply(gray, 235.0 / 255.0, 0.0, 1.0), [1.0, 1.0, 1.0]));
    }

    #[test]
    fn a_10_bit_in_16() {
        // 10 bit in una texture a 16: il bianco della TV e' 940, letto come 940/65535
        let ten = Color { matrix: Matrix::Bt2020, full: false, bits: 10 };
        let rows = yuv_to_rgb(ten, true, 0, false);
        let n = |v: f32| v / 65535.0;
        assert!(close(apply(rows, n(940.0), n(512.0), n(512.0)), [1.0, 1.0, 1.0]));
        assert!(close(apply(rows, n(64.0), n(512.0), n(512.0)), [0.0, 0.0, 0.0]));
        // P010: gli stessi 10 bit, in cima ai 16 (spostati di 6)
        let p010 = yuv_to_rgb(ten, true, 6, false);
        let m = |v: f32| v * 64.0 / 65535.0;
        assert!(close(apply(p010, m(940.0), m(512.0), m(512.0)), [1.0, 1.0, 1.0]));
        assert!(close(apply(p010, m(64.0), m(512.0), m(512.0)), [0.0, 0.0, 0.0]));
    }

    #[test]
    fn i_programmi_della_scheda_video_sono_validi() {
        for source in [SHADER, IMAGE_SHADER] {
            let module = naga::front::wgsl::parse_str(source).expect("WGSL che si legge");
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::empty())
                .validate(&module)
                .expect("WGSL valido");
        }
        assert_eq!(std::mem::size_of::<Params>(), 96, "come la struttura del programma");
        assert_eq!(std::mem::size_of::<ImageParams>(), 32);
    }

    #[test]
    fn le_immagini_dei_sottotitoli_seguono_il_video() {
        // una tela 1920x1080 sul video disegnato a meta', spostato di 100 in basso
        let video = [0.0, 100.0, 960.0, 540.0];
        assert_eq!(image_rect([960.0, 900.0, 400.0, 80.0], (1920, 1080), video), [480.0, 550.0, 200.0, 40.0]);
        // una tela vuota non divide per zero
        assert!(image_rect([1.0, 1.0, 1.0, 1.0], (0, 0), video).iter().all(|v| v.is_finite()));
    }

    #[test]
    fn al_centro_con_le_sue_proporzioni() {
        // 16:9 in una finestra quadrata: bande sopra e sotto
        assert_eq!(fit(16.0 / 9.0, [0.0, 0.0, 1600.0, 1600.0]), [0.0, 350.0, 1600.0, 900.0]);
        // 4:3 in una finestra larga: bande ai lati
        assert_eq!(fit(4.0 / 3.0, [0.0, 0.0, 1600.0, 900.0]), [200.0, 0.0, 1200.0, 900.0]);
        assert_eq!(fit(0.0, [1.0, 2.0, 3.0, 4.0]), [1.0, 2.0, 3.0, 4.0], "senza proporzioni: tutto");
    }
}
