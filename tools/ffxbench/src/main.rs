//! ffxbench: GPU cost of every FidelityFX upscaler provider a runtime folder
//! offers on the host device, measured with D3D12 timestamps around
//! `ffxDispatch`, on synthetic inputs. Usage:
//!   ffxbench <folder of amd_fidelityfx_loader_dx12.dll> [iterations]
//! Struct layouts follow the public ffx_api.h / ffx_upscale.h (and match
//! crates/larp-gpu/src/{ffx,fsr}.rs in vodka).

use std::ffi::c_void;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::Threading::*;
use windows::core::*;

#[repr(C)]
#[derive(Clone, Copy)]
struct Header {
    kind: u64,
    next: *mut Header,
}
impl Header {
    fn new(kind: u64) -> Self {
        Self { kind, next: std::ptr::null_mut() }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ResDesc {
    kind: u32,
    format: u32,
    width: u32,
    height: u32,
    depth: u32,
    mips: u32,
    flags: u32,
    usage: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Res {
    res: *mut c_void,
    desc: ResDesc,
    state: u32,
}
const NONE: Res = Res { res: std::ptr::null_mut(), desc: ResDesc { kind: 0, format: 0, width: 0, height: 0, depth: 0, mips: 0, flags: 0, usage: 0 }, state: 0 };
#[repr(C)]
struct Backend {
    header: Header,
    device: *mut c_void,
}
type Message = unsafe extern "C" fn(u32, *const u16);
#[repr(C)]
struct CreateUpscale {
    header: Header,
    flags: u32,
    max_render: [u32; 2],
    max_upscale: [u32; 2],
    message: Option<Message>,
}
#[repr(C)]
struct OverrideVersion {
    header: Header,
    version_id: u64,
}
#[repr(C)]
struct GetVersions {
    header: Header,
    create_desc_type: u64,
    device: *mut c_void,
    count: *mut u64,
    ids: *mut u64,
    names: *mut *const u8,
}
#[repr(C)]
struct ProviderVersion {
    header: Header,
    id: u64,
    name: *const u8,
}
#[repr(C)]
#[derive(Default)]
struct MemUsage {
    total: u64,
    aliasable: u64,
}
#[repr(C)]
struct QueryMem {
    header: Header,
    usage: *mut MemUsage,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct DispatchUpscale {
    header: Header,
    command_list: *mut c_void,
    resources: [Res; 7],
    jitter: [f32; 2],
    vectors_scale: [f32; 2],
    render: [u32; 2],
    upscale: [u32; 2],
    sharpen: u8,
    sharpness: f32,
    frame_ms: f32,
    pre_exposure: f32,
    reset: u8,
    planes: [f32; 2],
    fov: f32,
    meters: f32,
    flags: u32,
}
const _: () = {
    assert!(std::mem::size_of::<Res>() == 0x30);
    assert!(std::mem::size_of::<CreateUpscale>() == 0x30);
    assert!(std::mem::offset_of!(DispatchUpscale, jitter) == 0x168);
    assert!(std::mem::offset_of!(DispatchUpscale, sharpness) == 0x18C);
    assert!(std::mem::offset_of!(DispatchUpscale, reset) == 0x198);
    assert!(std::mem::size_of::<DispatchUpscale>() == 0x1B0);
};

const QUERY_GET_VERSIONS: u64 = 4;
const OVERRIDE_VERSION: u64 = 5;
const QUERY_GET_PROVIDER_VERSION: u64 = 6;
const CREATE_BACKEND_DX12: u64 = 2;
const CREATE_UPSCALE: u64 = 0x0001_0000;
const DISPATCH_UPSCALE: u64 = 0x0001_0001;
const QUERY_UPSCALE_GPU_MEMORY: u64 = 0x0001_0008;
const DEPTH_INVERTED: u32 = 1 << 3;
const AUTO_EXPOSURE: u32 = 1 << 5;
const DYNAMIC_RESOLUTION: u32 = 1 << 6;
const STATE_UNORDERED_ACCESS: u32 = 1 << 1;
const STATE_COMPUTE_READ: u32 = 1 << 2;

type Ctx = *mut c_void;
type FCreate = unsafe extern "C" fn(*mut Ctx, *mut Header, *const c_void) -> u32;
type FDestroy = unsafe extern "C" fn(*mut Ctx, *const c_void) -> u32;
type FQuery = unsafe extern "C" fn(*mut Ctx, *mut Header) -> u32;
type FDispatch = unsafe extern "C" fn(*mut Ctx, *const Header) -> u32;
struct Api {
    create: FCreate,
    destroy: FDestroy,
    query: FQuery,
    dispatch: FDispatch,
}

unsafe extern "C" fn message(kind: u32, text: *const u16) {
    if text.is_null() {
        return;
    }
    let mut n = 0;
    while unsafe { *text.add(n) } != 0 {
        n += 1;
    }
    let s = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, n) });
    eprintln!("  [ffx {}] {}", if kind == 0 { "error" } else { "warning" }, s.trim_end());
}

fn cstr(p: *const u8) -> String {
    if p.is_null() { "?".into() } else { unsafe { std::ffi::CStr::from_ptr(p.cast()) }.to_string_lossy().into_owned() }
}

struct Gpu {
    adapter: IDXGIAdapter3,
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    alloc: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    fence_value: u64,
    event: HANDLE,
}

impl Gpu {
    fn new() -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let adapter: IDXGIAdapter3 = factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?;
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device)?;
            let device = device.unwrap();
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })?;
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)?;
            list.Close()?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            let event = CreateEventW(None, false, false, None)?;
            Ok(Self { adapter, device, queue, alloc, list, fence, fence_value: 0, event })
        }
    }
    fn begin(&self) -> Result<()> {
        unsafe {
            self.alloc.Reset()?;
            self.list.Reset(&self.alloc, None)
        }
    }
    fn submit_wait(&mut self) -> Result<()> {
        unsafe {
            self.list.Close()?;
            self.queue.ExecuteCommandLists(&[Some(self.list.cast()?)]);
            self.fence_value += 1;
            self.queue.Signal(&self.fence, self.fence_value)?;
            self.fence.SetEventOnCompletion(self.fence_value, self.event)?;
            WaitForSingleObject(self.event, INFINITE);
            self.device.GetDeviceRemovedReason()
        }
    }
    fn texture(&self, w: u32, h: u32, format: DXGI_FORMAT, uav: bool, state: D3D12_RESOURCE_STATES) -> Result<ID3D12Resource> {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: w as u64,
            Height: h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: format,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Flags: if uav { D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS } else { D3D12_RESOURCE_FLAG_NONE },
            ..Default::default()
        };
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let mut r: Option<ID3D12Resource> = None;
        unsafe { self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r)? };
        Ok(r.unwrap())
    }
    fn buffer(&self, size: u64, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> Result<ID3D12Resource> {
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: size,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let mut r: Option<ID3D12Resource> = None;
        unsafe { self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r)? };
        Ok(r.unwrap())
    }
    /// Fills a texture (in COPY_DEST) with `texel(x, y)` bytes, then moves it to `after`.
    fn fill(&mut self, tex: &ID3D12Resource, bpp: usize, texel: impl Fn(u32, u32, &mut [u8]), after: D3D12_RESOURCE_STATES) -> Result<()> {
        unsafe {
            let desc = tex.GetDesc();
            let mut fp = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
            let mut total = 0u64;
            self.device.GetCopyableFootprints(&desc, 0, 1, 0, Some(&mut fp), None, None, Some(&mut total));
            let up = self.buffer(total, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ)?;
            let mut p: *mut c_void = std::ptr::null_mut();
            up.Map(0, None, Some(&mut p))?;
            let pitch = fp.Footprint.RowPitch as usize;
            for y in 0..desc.Height {
                let row = std::slice::from_raw_parts_mut((p as *mut u8).add(y as usize * pitch), desc.Width as usize * bpp);
                for x in 0..desc.Width as u32 {
                    texel(x, y, &mut row[x as usize * bpp..][..bpp]);
                }
            }
            up.Unmap(0, None);
            self.begin()?;
            let dst = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(tex),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let src = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&up),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: fp },
            };
            self.list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            let barrier = D3D12_RESOURCE_BARRIER {
                Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
                Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
                Anonymous: D3D12_RESOURCE_BARRIER_0 {
                    Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                        pResource: std::mem::transmute_copy(tex),
                        Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                        StateBefore: D3D12_RESOURCE_STATE_COPY_DEST,
                        StateAfter: after,
                    }),
                },
            };
            self.list.ResourceBarrier(&[barrier]);
            self.submit_wait()
        }
    }
}

fn ffx_res(tex: &ID3D12Resource, format: u32, uav: bool, state: u32) -> Res {
    let d = unsafe { tex.GetDesc() };
    Res {
        res: tex.as_raw(),
        desc: ResDesc { kind: 2, format, width: d.Width as u32, height: d.Height, depth: 1, mips: 1, flags: 0, usage: if uav { 2 } else { 0 } },
        state,
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
}

fn halton(mut i: u32, b: u32) -> f32 {
    let (mut f, mut r) = (1.0f32, 0.0f32);
    while i > 0 {
        f /= b as f32;
        r += f * (i % b) as f32;
        i /= b;
    }
    r
}

struct Stats {
    mean: f64,
    p50: f64,
    p95: f64,
    p99: f64,
    min: f64,
    max: f64,
}
fn stats(mut v: Vec<f64>) -> Stats {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |p: f64| v[((v.len() - 1) as f64 * p).round() as usize];
    Stats { mean: v.iter().sum::<f64>() / v.len() as f64, p50: q(0.5), p95: q(0.95), p99: q(0.99), min: v[0], max: *v.last().unwrap() }
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let folder = args.get(1).expect("usage: ffxbench <ffx folder> [iterations]").trim_end_matches(['\\', '/']).to_string();
    let iterations: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(300);
    let mut gpu = Gpu::new()?;
    let desc = unsafe { gpu.adapter.GetDesc2()? };
    let name = String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_string();
    let mut power = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut power)? };
    println!("adapter: {name} (vendor {:#06x}, device {:#06x}); AC power: {}; battery {}%", desc.VendorId, desc.DeviceId, power.ACLineStatus, power.BatteryLifePercent);

    let path: Vec<u16> = format!(r"{folder}\amd_fidelityfx_loader_dx12.dll").encode_utf16().chain([0]).collect();
    let module = unsafe { LoadLibraryExW(PCWSTR(path.as_ptr()), None, LOAD_WITH_ALTERED_SEARCH_PATH)? };
    let sym = |n: &[u8]| unsafe { GetProcAddress(module, PCSTR(n.as_ptr())).expect("missing ffx export") as usize };
    let api = unsafe {
        Api {
            create: std::mem::transmute::<usize, FCreate>(sym(b"ffxCreateContext\0")),
            destroy: std::mem::transmute::<usize, FDestroy>(sym(b"ffxDestroyContext\0")),
            query: std::mem::transmute::<usize, FQuery>(sym(b"ffxQuery\0")),
            dispatch: std::mem::transmute::<usize, FDispatch>(sym(b"ffxDispatch\0")),
        }
    };

    // Versions offered on this device.
    let mut count = 0u64;
    let mut q = GetVersions { header: Header::new(QUERY_GET_VERSIONS), create_desc_type: CREATE_UPSCALE, device: gpu.device.as_raw(), count: &mut count, ids: std::ptr::null_mut(), names: std::ptr::null_mut() };
    let r = unsafe { (api.query)(std::ptr::null_mut(), &mut q.header) };
    let mut ids = vec![0u64; count as usize];
    let mut names = vec![std::ptr::null::<u8>(); count as usize];
    q.ids = ids.as_mut_ptr();
    q.names = names.as_mut_ptr();
    if count > 0 {
        unsafe { (api.query)(std::ptr::null_mut(), &mut q.header) };
    }
    let versions: Vec<(u64, String)> = ids.iter().zip(&names).map(|(&i, &n)| (i, cstr(n))).collect();
    println!("loader: {folder}\\amd_fidelityfx_loader_dx12.dll; query result {r}; upscaler versions offered: {:?}", versions.iter().map(|v| &v.1).collect::<Vec<_>>());

    let freq = unsafe { gpu.queue.GetTimestampFrequency()? } as f64;
    // (output, render) cases: the Legion Go's 1280x800/1920x1200 panel at 16:9 game sizes.
    let outputs: [(u32, u32); 2] = [(1280, 720), (1920, 1080)];
    let cases: [((u32, u32), (u32, u32), &str); 7] = [
        ((1280, 720), (1280, 720), "720p native AA"),
        ((1280, 720), (853, 480), "720p quality 1.5x"),
        ((1280, 720), (640, 360), "720p performance 2x"),
        ((1920, 1080), (1280, 720), "1080p quality 1.5x"),
        ((1920, 1080), (1114, 626), "1080p balanced 1.7x"),
        ((1920, 1080), (960, 540), "1080p performance 2x"),
        ((1920, 1080), (640, 360), "1080p ultra perf 3x"),
    ];

    // Providers are interleaved batch by batch inside each case, so every
    // provider of a run sees the same clocks and temperature (the Z1 Extreme
    // drops ~35% GPU clock after minutes of sustained load at its TDP).
    println!("\n| provider | case | render -> output | mean ms | p50 | p95 | p99 | min | max | ctx GPU MB (ffx) |");
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for &(ow, oh) in &outputs {
        let mut ctxs: Vec<(Ctx, String, f64)> = Vec::new();
        for (vid, vname) in &versions {
            let mut ov = OverrideVersion { header: Header::new(OVERRIDE_VERSION), version_id: *vid };
            let mut backend = Backend { header: Header::new(CREATE_BACKEND_DX12), device: gpu.device.as_raw() };
            backend.header.next = &mut ov.header;
            let mut create = CreateUpscale {
                header: Header { kind: CREATE_UPSCALE, next: &mut backend.header },
                flags: DEPTH_INVERTED | AUTO_EXPOSURE | DYNAMIC_RESOLUTION,
                max_render: [ow, oh],
                max_upscale: [ow, oh],
                message: Some(message),
            };
            let mut ctx: Ctx = std::ptr::null_mut();
            let rc = unsafe { (api.create)(&mut ctx, &mut create.header, std::ptr::null()) };
            if rc != 0 || ctx.is_null() {
                println!("| {vname} | create {ow}x{oh} | FAILED rc={rc} | | | | | | | |");
                continue;
            }
            let mut pv = ProviderVersion { header: Header::new(QUERY_GET_PROVIDER_VERSION), id: 0, name: std::ptr::null() };
            unsafe { (api.query)(&mut ctx, &mut pv.header) };
            let mut mem = MemUsage::default();
            let mut qm = QueryMem { header: Header::new(QUERY_UPSCALE_GPU_MEMORY), usage: &mut mem };
            unsafe { (api.query)(&mut ctx, &mut qm.header) };
            ctxs.push((ctx, cstr(pv.name), mem.total as f64 / 1048576.0));
        }

        for &((cw, ch), (rw, rh), label) in cases.iter().filter(|c| c.0 == (ow, oh)) {
            let mut rng = Rng(0x9E37_79B9_7F4A_7C15 ^ (rw as u64 * 31 + rh as u64));
            let color = gpu.texture(rw, rh, DXGI_FORMAT_R16G16B16A16_FLOAT, false, D3D12_RESOURCE_STATE_COPY_DEST)?;
            let depth = gpu.texture(rw, rh, DXGI_FORMAT_R32_FLOAT, false, D3D12_RESOURCE_STATE_COPY_DEST)?;
            let mv = gpu.texture(rw, rh, DXGI_FORMAT_R16G16_FLOAT, false, D3D12_RESOURCE_STATE_COPY_DEST)?;
            let out = gpu.texture(cw, ch, DXGI_FORMAT_R16G16B16A16_FLOAT, true, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)?;
            let srv = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
            let noise: Vec<u16> = (0..(rw * rh * 4)).map(|_| (rng.next() % 0x3800) as u16).collect();
            gpu.fill(&color, 8, |x, y, t| {
                for c in 0..4 {
                    let v = noise[((y * rw + x) * 4 + c) as usize];
                    t[c as usize * 2..][..2].copy_from_slice(&v.to_le_bytes());
                }
            }, srv)?;
            gpu.fill(&depth, 4, |x, y, t| {
                let d = 0.05 + 0.9 * ((x as f32 / rw as f32) * 0.5 + (y as f32 / rh as f32) * 0.5);
                t.copy_from_slice(&d.to_le_bytes());
            }, srv)?;
            let mvn: Vec<u16> = (0..(rw * rh * 2)).map(|_| 0x1C00 + (rng.next() % 0x0800) as u16 | ((rng.next() & 1) << 15) as u16).collect();
            gpu.fill(&mv, 4, |x, y, t| {
                let i = ((y * rw + x) * 2) as usize;
                t[..2].copy_from_slice(&mvn[i].to_le_bytes());
                t[2..].copy_from_slice(&mvn[i + 1].to_le_bytes());
            }, srv)?;

            let warm = 30usize;
            let total = warm + iterations;
            let batch = 10usize;
            let template = DispatchUpscale {
                header: Header::new(DISPATCH_UPSCALE),
                command_list: std::ptr::null_mut(),
                resources: [
                    ffx_res(&color, 4, false, STATE_COMPUTE_READ),
                    ffx_res(&depth, 28, false, STATE_COMPUTE_READ),
                    ffx_res(&mv, 18, false, STATE_COMPUTE_READ),
                    NONE,
                    NONE,
                    NONE,
                    ffx_res(&out, 4, true, STATE_UNORDERED_ACCESS),
                ],
                jitter: [0.0; 2],
                vectors_scale: [rw as f32, rh as f32],
                render: [rw, rh],
                upscale: [cw, ch],
                sharpen: 0,
                sharpness: 0.0,
                frame_ms: 33.3,
                pre_exposure: 1.0,
                reset: 1,
                planes: [1000.0, 0.1],
                fov: 1.0,
                meters: 1.0,
                flags: 0,
            };
            struct Run {
                heap: ID3D12QueryHeap,
                readback: ID3D12Resource,
                d: DispatchUpscale,
                failed: u32,
            }
            let mut runs: Vec<Run> = Vec::new();
            for _ in &ctxs {
                let mut h: Option<ID3D12QueryHeap> = None;
                unsafe { gpu.device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: (total * 2) as u32, NodeMask: 0 }, &mut h)? };
                let readback = gpu.buffer((total * 2 * 8) as u64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST)?;
                runs.push(Run { heap: h.unwrap(), readback, d: template, failed: 0 });
            }
            let mut i = 0usize;
            while i < total {
                let n = batch.min(total - i);
                for (v, run) in runs.iter_mut().enumerate() {
                    gpu.begin()?;
                    for k in i..i + n {
                        run.d.command_list = gpu.list.as_raw();
                        run.d.jitter = [halton(k as u32 % 32 + 1, 2) - 0.5, halton(k as u32 % 32 + 1, 3) - 0.5];
                        unsafe { gpu.list.EndQuery(&run.heap, D3D12_QUERY_TYPE_TIMESTAMP, (k * 2) as u32) };
                        if unsafe { (api.dispatch)(&mut ctxs[v].0, &run.d.header) } != 0 {
                            run.failed += 1;
                        }
                        run.d.reset = 0;
                        unsafe { gpu.list.EndQuery(&run.heap, D3D12_QUERY_TYPE_TIMESTAMP, (k * 2 + 1) as u32) };
                    }
                    unsafe { gpu.list.ResolveQueryData(&run.heap, D3D12_QUERY_TYPE_TIMESTAMP, (i * 2) as u32, (n * 2) as u32, &run.readback, (i * 2 * 8) as u64) };
                    gpu.submit_wait()?;
                }
                i += n;
            }
            for (v, run) in runs.iter().enumerate() {
                let mut p: *mut c_void = std::ptr::null_mut();
                unsafe { run.readback.Map(0, None, Some(&mut p))? };
                let ts = unsafe { std::slice::from_raw_parts(p as *const u64, total * 2) };
                let ms: Vec<f64> = (warm..total).map(|k| (ts[k * 2 + 1].wrapping_sub(ts[k * 2])) as f64 * 1000.0 / freq).collect();
                unsafe { run.readback.Unmap(0, None) };
                let s = stats(ms);
                println!(
                    "| {} | {label}{} | {rw}x{rh} -> {cw}x{ch} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | {:.3} | {:.0} |",
                    ctxs[v].1,
                    if run.failed > 0 { format!(" ({} dispatch errors)", run.failed) } else { String::new() },
                    s.mean, s.p50, s.p95, s.p99, s.min, s.max, ctxs[v].2
                );
            }
        }
        for (ctx, _, _) in ctxs.iter_mut() {
            unsafe { (api.destroy)(ctx, std::ptr::null()) };
        }
    }
    Ok(())
}
