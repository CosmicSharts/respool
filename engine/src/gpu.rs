//! A thin layer over the graphics chip: pictures in, small programs run over them, pictures out.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const PIC: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub name: String,
    pub kind: String,
    linear: wgpu::Sampler,
    /// Programs that were prepared before, by name, so that a changed setting shows at once.
    ready: Mutex<HashMap<&'static str, Kernel>>,
    /// Milliseconds of every run of each program at each size, when somebody wants to know.
    times: Option<Mutex<HashMap<(&'static str, u32, u32, u32), Vec<f32>>>>,
}

/// A picture on the graphics chip, or a stack of them: brightness, two colour differences and a fourth value.
#[derive(Clone)]
pub struct Pic {
    pub view: wgpu::TextureView,
    pub tex: wgpu::Texture,
    pub w: u32,
    pub h: u32,
}

impl Pic {
    /// One picture out of a stack.
    pub fn layer(&self, i: u32) -> Pic {
        let view = self.tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2), base_array_layer: i, array_layer_count: Some(1), ..Default::default() });
        Pic { view, tex: self.tex.clone(), w: self.w, h: self.h }
    }
}

#[derive(Clone)]
pub struct Kernel {
    pub name: &'static str,
    pipe: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    group: (u32, u32),
}

/// What a small program can be given, in the order its bindings are numbered.
pub enum Arg<'a> {
    Pic(&'a Pic),
    Buf(&'a wgpu::Buffer),
    Smooth,
}

impl<'a> From<&'a Pic> for Arg<'a> {
    fn from(p: &'a Pic) -> Self {
        Arg::Pic(p)
    }
}
impl<'a> From<&'a wgpu::Buffer> for Arg<'a> {
    fn from(p: &'a wgpu::Buffer) -> Self {
        Arg::Buf(p)
    }
}

/// Settings for the programs of one batch of work, all written in one go.
pub struct Batch<'g> {
    gpu: &'g Gpu,
    enc: wgpu::CommandEncoder,
    settings: Vec<u8>,
    buffer: wgpu::Buffer,
    steps: Vec<Step>,
    timed: Option<(wgpu::QuerySet, Vec<(&'static str, u32, u32, u32)>)>,
}

struct Step {
    name: &'static str,
    pipe: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
    count: (u32, u32, u32),
}

const SETTINGS: u64 = 256 * 512;

#[derive(Debug, Clone)]
pub struct NoGpu(pub String);

impl std::fmt::Display for NoGpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// While tuning, programs can be read from a folder instead of the ones built in, so that a change needs no new build.
fn live(name: &str) -> Option<String> {
    let d = std::path::PathBuf::from(std::env::var_os("RESTORE_WGSL")?);
    let read = |n: &str| std::fs::read_to_string(d.join(format!("{n}.wgsl"))).ok();
    if matches!(name, "finish" | "show") { Some(read("last")? + &read(name)?) } else { read(name) }
}

impl Gpu {
    pub fn new() -> Result<Arc<Self>, NoGpu> {
        // On Windows DirectX is asked first and alone: some drivers crash as soon as they are asked for another way.
        let ways: &[wgpu::Backends] = if cfg!(windows) { &[wgpu::Backends::DX12, wgpu::Backends::VULKAN] } else { &[wgpu::Backends::PRIMARY] };
        let ways = wgpu::Backends::from_env().map_or(ways.to_vec(), |w| vec![w]);
        let mut why = String::new();
        for backends in ways {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, ..wgpu::InstanceDescriptor::new_without_display_handle() });
            match pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })) {
                Ok(a) => return Self::on(&a),
                Err(e) => why = e.to_string(),
            }
        }
        Err(NoGpu(format!("No graphics chip can be used here ({why}).")))
    }

    /// Opens its own connection to a graphics chip, so long work never holds up the window.
    pub fn on(adapter: &wgpu::Adapter) -> Result<Arc<Self>, NoGpu> {
        let info = adapter.get_info();
        let most = adapter.limits();
        let mut limits = wgpu::Limits::downlevel_defaults().using_resolution(most.clone());
        limits.max_storage_buffer_binding_size = most.max_storage_buffer_binding_size.min(1 << 28);
        limits.max_buffer_size = most.max_buffer_size.min(1 << 28);
        limits.max_storage_textures_per_shader_stage = most.max_storage_textures_per_shader_stage.min(8);
        limits.max_sampled_textures_per_shader_stage = most.max_sampled_textures_per_shader_stage.min(32);
        limits.max_storage_buffers_per_shader_stage = most.max_storage_buffers_per_shader_stage.min(8);
        limits.max_compute_workgroup_storage_size = most.max_compute_workgroup_storage_size.min(32768);
        limits.max_compute_invocations_per_workgroup = most.max_compute_invocations_per_workgroup.min(1024);
        limits.max_compute_workgroup_size_x = most.max_compute_workgroup_size_x.min(1024);
        limits.max_compute_workgroup_size_y = most.max_compute_workgroup_size_y.min(1024);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("restorer"),
            required_features: adapter.features() & (wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_PASSES),
            required_limits: limits,
            memory_hints: wgpu::MemoryHints::Performance,
            ..Default::default()
        }))
        .map_err(|e| NoGpu(format!("The graphics chip {} could not be opened ({e}).", info.name)))?;
        Ok(Self::shared(device, queue, info.name, format!("{:?}", info.backend)))
    }

    /// Works on a connection that is open already, such as the window's own.
    pub fn shared(device: wgpu::Device, queue: wgpu::Queue, name: String, kind: String) -> Arc<Self> {
        let linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("smooth"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let times = (std::env::var_os("RESTORE_TIMES").is_some() && device.features().contains(wgpu::Features::TIMESTAMP_QUERY)).then(Default::default);
        Arc::new(Self { device, queue, name, kind, linear, ready: Default::default(), times })
    }

    pub fn pic(&self, w: u32, h: u32) -> Pic {
        self.pic_as(w, h, 1, PIC).layer(0)
    }

    /// A stack of `n` pictures.
    pub fn pics(&self, w: u32, h: u32, n: u32) -> Pic {
        self.pic_as(w, h, n, PIC)
    }

    /// A picture in plain colours that a window can show.
    pub fn screen(&self, w: u32, h: u32) -> Pic {
        self.pic_as(w, h, 1, wgpu::TextureFormat::Rgba8Unorm).layer(0)
    }

    fn pic_as(&self, w: u32, h: u32, n: u32, format: wgpu::TextureFormat) -> Pic {
        let tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: n },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        Pic { view: tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() }), tex, w, h }
    }

    pub fn buffer(&self, bytes: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes.div_ceil(4) * 4, usage, mapped_at_creation: false })
    }

    /// Prepares every program ahead of time, several at once, so that the first picture need not wait for them.
    /// Tells if the driver of this chip refuses one.
    pub fn warm(&self) -> Result<(), String> {
        let next = std::sync::atomic::AtomicUsize::new(0);
        let refused = Mutex::new(Ok(()));
        std::thread::scope(|s| {
            for _ in 0..4 {
                s.spawn(|| {
                    while let Some(p) = crate::PROGRAMS.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        if let Err(e) = self.prepare(p.0) {
                            *refused.lock().unwrap() = Err(e);
                            return;
                        }
                    }
                });
            }
        });
        refused.into_inner().unwrap()
    }

    pub fn kernel(&self, name: &'static str) -> Kernel {
        self.prepare(name).unwrap_or_else(|e| panic!("{e}"))
    }

    /// Prepares a small program, once for each name. The code in `common` is put in front of each.
    pub fn prepare(&self, name: &'static str) -> Result<Kernel, String> {
        if let Some(k) = self.ready.lock().unwrap().get(name) {
            return Ok(k.clone());
        }
        let code = crate::PROGRAMS.iter().find(|p| p.0 == name).unwrap_or_else(|| panic!("there is no program called {name}")).1;
        let full = format!("{}\n{}", include_str!("wgsl/common.wgsl"), live(name).as_deref().unwrap_or(code));
        // These two are told how many groups to run, one for each line or picture; all others how many samples.
        let group = if matches!(name, "lines" | "settle") {
            (1, 1)
        } else {
            let at = full.find("@workgroup_size(").expect("a size for its groups") + 16;
            let mut n = full[at..].split([',', ')']).map(|v| v.trim().parse::<u32>().expect("sizes in plain numbers"));
            (n.next().unwrap(), n.next().unwrap())
        };
        let (pipe, layout) = self.against(|| self.module(name, full)).and_then(|module| {
            self.against(|| {
                let pipe = self.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(name),
                    layout: None,
                    module: &module,
                    entry_point: Some("main"),
                    compilation_options: wgpu::PipelineCompilationOptions { zero_initialize_workgroup_memory: false, ..Default::default() },
                    cache: None,
                });
                let layout = pipe.get_bind_group_layout(0);
                (pipe, layout)
            })
        })?;
        let k = Kernel { name, pipe, layout, group };
        self.ready.lock().unwrap().insert(name, k.clone());
        Ok(k)
    }

    /// Makes something, unless the library or the chip's compiler is against it.
    fn against<T>(&self, make: impl FnOnce() -> T) -> Result<T, String> {
        let rules = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let driver = self.device.push_error_scope(wgpu::ErrorFilter::Internal);
        let made = make();
        let (a, b) = (pollster::block_on(driver.pop()), pollster::block_on(rules.pop()));
        a.or(b).map_or(Ok(made), |e| Err(e.to_string()))
    }

    fn module(&self, name: &str, code: String) -> wgpu::ShaderModule {
        let d = wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(code.into()) };
        // The library puts a counter into every loop, in case a program never ends. That costs an eighth of all the time.
        // SAFETY: the programs are our own, and each of their loops counts up to a number that is known beforehand.
        unsafe { self.device.create_shader_module_trusted(d, wgpu::ShaderRuntimeChecks { force_loop_bounding: false, ..wgpu::ShaderRuntimeChecks::checked() }) }
    }

    pub fn batch(&self) -> Batch<'_> {
        Batch {
            gpu: self,
            enc: self.device.create_command_encoder(&Default::default()),
            settings: Vec::with_capacity(16384),
            buffer: self.buffer(SETTINGS, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST),
            steps: vec![],
            timed: self.times.as_ref().map(|_| (self.device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 1024 }), vec![])),
        }
    }

    /// For each program and size: how often it ran, its middle time and that of the fastest tenth, in milliseconds.
    /// Other programs share the chip, so the fastest tenth says best what it really costs.
    pub fn spent(&self) -> Vec<(String, usize, f32, f32)> {
        let Some(t) = &self.times else { return vec![] };
        let mut v: Vec<_> = t
            .lock()
            .unwrap()
            .iter()
            .map(|((n, w, h, d), t)| {
                let runs = t.len();
                // A clock that did not run says nothing.
                let mut t: Vec<f32> = t.iter().copied().filter(|t| *t > 0.).collect();
                if t.is_empty() {
                    t.push(0.);
                }
                t.sort_by(f32::total_cmp);
                (if *w == 0 { n.to_string() } else { format!("{n} {w}x{h}x{d}") }, runs, t[t.len() / 2], t[t.len() / 10])
            })
            .collect();
        v.sort_by(|a, b| (b.1 as f32 * b.3).total_cmp(&(a.1 as f32 * a.3)));
        v
    }

    /// Lets the chip get on with its work; with `all` it waits until everything is finished.
    pub fn poll(&self, all: bool) {
        let _ = self.device.poll(if all { wgpu::PollType::wait_indefinitely() } else { wgpu::PollType::Poll });
    }

    pub fn wait_for(&self, i: wgpu::SubmissionIndex) {
        let _ = self.device.poll(wgpu::PollType::Wait { submission_index: Some(i), timeout: None });
    }
}

impl<'g> Batch<'g> {
    /// Runs `k` over an area of `w` by `h` samples. Settings come first in the program (binding 0), then `args`.
    pub fn run<P: bytemuck::Pod>(&mut self, k: &Kernel, settings: &P, args: &[Arg], w: u32, h: u32) {
        self.run_deep(k, settings, args, w, h, 1);
    }

    /// The same for `n` pictures at once: the program is told which one by the third part of its place.
    pub fn run_deep<P: bytemuck::Pod>(&mut self, k: &Kernel, settings: &P, args: &[Arg], w: u32, h: u32, n: u32) {
        let at = self.settings.len() as u64;
        let bytes = bytemuck::bytes_of(settings);
        self.settings.extend_from_slice(bytes);
        self.settings.resize(self.settings.len().div_ceil(256) * 256, 0);
        assert!(self.settings.len() as u64 <= SETTINGS, "too many steps in one batch");
        let size = std::num::NonZeroU64::new((bytes.len() as u64).div_ceil(16) * 16);
        let mut entries = Vec::with_capacity(args.len() + 1);
        entries.push(wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.buffer, offset: at, size }) });
        for (i, a) in args.iter().enumerate() {
            entries.push(wgpu::BindGroupEntry {
                binding: i as u32 + 1,
                resource: match a {
                    Arg::Pic(p) => wgpu::BindingResource::TextureView(&p.view),
                    Arg::Buf(b) => b.as_entire_binding(),
                    Arg::Smooth => wgpu::BindingResource::Sampler(&self.gpu.linear),
                },
            });
        }
        let bind = self.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(k.name), layout: &k.layout, entries: &entries });
        self.steps.push(Step { name: k.name, pipe: k.pipe.clone(), bind, count: (w.div_ceil(k.group.0), h.div_ceil(k.group.1), n) });
    }

    fn flush(&mut self) {
        if self.steps.is_empty() {
            return;
        }
        if let Some((set, names)) = &mut self.timed {
            for s in self.steps.drain(..) {
                let n = names.len() as u32 * 2;
                names.push((s.name, s.count.0, s.count.1, s.count.2));
                let mut pass = self.enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: set, beginning_of_pass_write_index: Some(n), end_of_pass_write_index: Some(n + 1) }) });
                pass.set_pipeline(&s.pipe);
                pass.set_bind_group(0, &s.bind, &[]);
                pass.dispatch_workgroups(s.count.0, s.count.1, s.count.2);
            }
            return;
        }
        let mut pass = self.enc.begin_compute_pass(&Default::default());
        for s in self.steps.drain(..) {
            pass.set_pipeline(&s.pipe);
            pass.set_bind_group(0, &s.bind, &[]);
            pass.dispatch_workgroups(s.count.0, s.count.1, s.count.2);
        }
    }

    pub fn copy_buffer(&mut self, from: &wgpu::Buffer, to: &wgpu::Buffer, bytes: u64) {
        self.flush();
        self.enc.copy_buffer_to_buffer(from, 0, to, 0, bytes.div_ceil(4) * 4);
    }

    pub fn submit(mut self) -> wgpu::SubmissionIndex {
        self.flush();
        if !self.settings.is_empty() {
            self.gpu.queue.write_buffer(&self.buffer, 0, &self.settings);
        }
        let Some((set, names)) = self.timed.take().filter(|t| !t.1.is_empty()) else {
            return self.gpu.queue.submit([self.enc.finish()]);
        };
        let n = names.len() as u32 * 2;
        let g = self.gpu;
        let a = g.buffer(n as u64 * 8, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let b = g.buffer(n as u64 * 8, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        self.enc.resolve_query_set(&set, 0..n, &a, 0);
        self.enc.copy_buffer_to_buffer(&a, 0, &b, 0, n as u64 * 8);
        let i = g.queue.submit([self.enc.finish()]);
        b.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        g.wait_for(i.clone());
        if let Ok(v) = b.slice(..).get_mapped_range() {
            let t: Vec<u64> = v.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
            let k = g.queue.get_timestamp_period() as f64 * 1e-6;
            let mut all = g.times.as_ref().unwrap().lock().unwrap();
            all.entry(("all together", 0, 0, 0)).or_default().push((t.iter().max().unwrap() - t.iter().min().unwrap()) as f32 * k as f32);
            for (q, name) in names.iter().enumerate() {
                all.entry(*name).or_default().push((t[2 * q + 1].saturating_sub(t[2 * q]) as f64 * k) as f32);
            }
        }
        i
    }
}
