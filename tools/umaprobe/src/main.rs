//! umaprobe: on a GPU that shares the system's memory (an APU such as the
//! Legion Go's Radeon 780M), can D3D12 use the title's physical pages
//! directly instead of host copies of them?
//!
//! `larp_hle`'s `xmem` serves the console's physical pages from pagefile-
//! backed sections (`CreateFileMappingW`, 64 KiB pages) mapped into the
//! title's addresses. `crate::shadow` in `larp-gpu` keeps a host copy of
//! every title buffer a draw uses and brings it up to date before each
//! submission. This probe asks the driver, outside the game:
//!
//! 1. a heap over such a section (`OpenExistingHeapFromFileMapping`);
//! 2. a buffer placed in it: does the GPU read the section's bytes?
//! 3. a reserved buffer whose 64 KiB tiles map scattered pages of it, as a
//!    title buffer's pages are scattered: does the GPU read them in order?
//! 4. a GPU write through it: does the CPU's view of the section see it?
//! 5. how fast the GPU copies out of it, against a default-heap buffer.
//! 6. a heap over plain `VirtualAlloc` memory (`OpenExistingHeapFromAddress`).
//!
//! Nothing here touches the game. Usage: `umaprobe [MiB for the copy test]`.

use std::ffi::c_void;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::core::*;

const PAGE: usize = 64 << 10;

struct Gpu {
    device: ID3D12Device,
    queue: ID3D12CommandQueue,
    alloc: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    value: u64,
    event: HANDLE,
}

impl Gpu {
    fn new() -> Result<Self> {
        unsafe {
            let factory: IDXGIFactory6 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let adapter: IDXGIAdapter1 = factory.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?;
            let desc = adapter.GetDesc1()?;
            let name = String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_owned();
            println!("adapter: {name} (vendor {:#06x}, dedicated {} MiB, shared {} MiB)",
                desc.VendorId, desc.DedicatedVideoMemory >> 20, desc.SharedSystemMemory >> 20);
            let mut device: Option<ID3D12Device> = None;
            D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device)?;
            let device = device.unwrap();
            let queue: ID3D12CommandQueue =
                device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })?;
            let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)?;
            list.Close()?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?;
            let event = CreateEventW(None, false, false, None)?;
            Ok(Self { device, queue, alloc, list, fence, value: 0, event })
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
            self.wait()
        }
    }

    fn wait(&mut self) -> Result<()> {
        unsafe {
            self.value += 1;
            self.queue.Signal(&self.fence, self.value)?;
            self.fence.SetEventOnCompletion(self.value, self.event)?;
            WaitForSingleObject(self.event, INFINITE);
            self.device.GetDeviceRemovedReason()
        }
    }

    fn buffer(&self, size: u64, kind: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> Result<ID3D12Resource> {
        let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
        let mut r: Option<ID3D12Resource> = None;
        unsafe { self.device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &buffer_desc(size), state, None, &mut r)? };
        Ok(r.unwrap())
    }

    fn placed(&self, heap: &ID3D12Heap, offset: u64, size: u64) -> Result<ID3D12Resource> {
        let mut r: Option<ID3D12Resource> = None;
        unsafe { self.device.CreatePlacedResource(heap, offset, &cross(size), D3D12_RESOURCE_STATE_COMMON, None, &mut r)? };
        Ok(r.unwrap())
    }

    fn reserved(&self, size: u64, cross_adapter: bool) -> Result<ID3D12Resource> {
        let desc = if cross_adapter { cross(size) } else { buffer_desc(size) };
        let mut r: Option<ID3D12Resource> = None;
        unsafe { self.device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut r)? };
        Ok(r.unwrap())
    }

    /// Maps tile `i` of `resource` to heap tile `pages[i]`.
    fn map_tiles(&self, resource: &ID3D12Resource, heap: &ID3D12Heap, pages: &[u32]) {
        let start = D3D12_TILED_RESOURCE_COORDINATE::default();
        let size = D3D12_TILE_REGION_SIZE { NumTiles: pages.len() as u32, ..Default::default() };
        let flags = vec![D3D12_TILE_RANGE_FLAG_NONE; pages.len()];
        let counts = vec![1u32; pages.len()];
        unsafe {
            self.queue.UpdateTileMappings(
                resource,
                1,
                Some(&start),
                Some(&size),
                heap,
                pages.len() as u32,
                Some(flags.as_ptr()),
                Some(pages.as_ptr()),
                Some(counts.as_ptr()),
                D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
    }

    /// Copies `size` bytes of `from` into a readback buffer and returns them.
    fn read(&mut self, from: &ID3D12Resource, size: u64) -> Result<Vec<u8>> {
        let back = self.buffer(size, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST)?;
        self.begin()?;
        unsafe { self.list.CopyBufferRegion(&back, 0, from, 0, size) };
        self.submit_wait()?;
        let mut p: *mut c_void = std::ptr::null_mut();
        unsafe { back.Map(0, None, Some(&mut p))? };
        let bytes = unsafe { std::slice::from_raw_parts(p as *const u8, size as usize) }.to_vec();
        unsafe { back.Unmap(0, None) };
        Ok(bytes)
    }

    /// GPU milliseconds of `runs` copies of `size` bytes from `from` to `to`, median.
    fn copy_ms(&mut self, from: &ID3D12Resource, to: &ID3D12Resource, size: u64, runs: usize) -> Result<f64> {
        let freq = unsafe { self.queue.GetTimestampFrequency()? } as f64;
        let mut queries: Option<ID3D12QueryHeap> = None;
        unsafe {
            self.device.CreateQueryHeap(
                &D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 },
                &mut queries,
            )?
        };
        let queries = queries.unwrap();
        let stamps = self.buffer(16, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST)?;
        let mut times = Vec::new();
        for _ in 0..runs {
            self.begin()?;
            unsafe {
                self.list.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 0);
                self.list.CopyBufferRegion(to, 0, from, 0, size);
                self.list.EndQuery(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 1);
                self.list.ResolveQueryData(&queries, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &stamps, 0);
            }
            self.submit_wait()?;
            let mut p: *mut c_void = std::ptr::null_mut();
            unsafe { stamps.Map(0, None, Some(&mut p))? };
            let t = unsafe { std::slice::from_raw_parts(p as *const u64, 2) };
            times.push((t[1].wrapping_sub(t[0])) as f64 * 1000.0 / freq);
            unsafe { stamps.Unmap(0, None) };
        }
        times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        Ok(times[times.len() / 2])
    }
}

fn buffer_desc(size: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    }
}

/// A buffer that may live in a cross-adapter heap, as a heap opened from a
/// section is.
fn cross(size: u64) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC { Flags: D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER, ..buffer_desc(size) }
}

/// The word at `word` of page `page`, as the section is filled.
fn pattern(page: usize, word: usize) -> u32 {
    ((page as u32) << 16) | (word as u32 & 0xffff)
}

/// Whether `bytes` are the pages `pages` of the pattern, in that order.
fn holds(bytes: &[u8], pages: &[usize]) -> std::result::Result<(), String> {
    for (i, &page) in pages.iter().enumerate() {
        let words = &bytes[i * PAGE..(i + 1) * PAGE];
        for w in 0..PAGE / 4 {
            let got = u32::from_le_bytes(words[w * 4..w * 4 + 4].try_into().unwrap());
            if got != pattern(page, w) {
                return Err(format!("tile {i} word {w}: {got:#010x}, wanted page {page} ({:#010x})", pattern(page, w)));
            }
        }
    }
    Ok(())
}

fn say(name: &str, result: std::result::Result<String, String>) -> bool {
    match result {
        Ok(text) => {
            println!("PASS {name}: {text}");
            true
        }
        Err(text) => {
            println!("FAIL {name}: {text}");
            false
        }
    }
}

const TESTS: &[&str] = &["placed", "tiles", "tiles-cross", "write", "speed", "speed-tiles", "address", "big", "big-reserved", "blocks", "tiles-address", "tiles-address-cross"];

/// Physical memory free now, MiB.
fn free_mib() -> u64 {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut status).ok() };
    status.ullAvailPhys >> 20
}

/// `umaprobe <test> [MiB]`, one test per process: a test that hangs the GPU
/// leaves the device removed for every test after it.
fn main() -> Result<()> {
    let test = std::env::args().nth(1).unwrap_or_default();
    if !TESTS.contains(&test.as_str()) {
        println!("usage: umaprobe <{}> [MiB for the copy test]", TESTS.join("|"));
        return Ok(());
    }
    let copy_mib: usize = std::env::args().nth(2).and_then(|a| a.parse().ok()).unwrap_or(128);
    let mut gpu = Gpu::new()?;
    unsafe {
        let mut arch = D3D12_FEATURE_DATA_ARCHITECTURE1::default();
        gpu.device.CheckFeatureSupport(D3D12_FEATURE_ARCHITECTURE1, (&raw mut arch).cast(), size_of_val(&arch) as u32)?;
        let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
        gpu.device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32)?;
        println!(
            "UMA={} cache-coherent UMA={} resource heap tier={} tiled resources tier={}",
            arch.UMA.as_bool(), arch.CacheCoherentUMA.as_bool(), options.ResourceHeapTier.0, options.TiledResourcesTier.0
        );
    }

    if test == "tiles-address" || test == "tiles-address-cross" {
        // Tiles of a reserved buffer over a heap opened from VirtualAlloc
        // memory (a streaming block), pages in a scattered order.
        let r = (|| -> std::result::Result<String, String> {
            let bytes = 8 * PAGE;
            let memory = unsafe { VirtualAlloc(None, bytes, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
            if memory.is_null() {
                return Err("VirtualAlloc failed".into());
            }
            let words = unsafe { std::slice::from_raw_parts_mut(memory as *mut u32, bytes / 4) };
            for page in 0..8 {
                for w in 0..PAGE / 4 {
                    words[page * PAGE / 4 + w] = pattern(page, w);
                }
            }
            let heap: ID3D12Heap = unsafe { gpu.device.cast::<ID3D12Device3>().map_err(|e| e.to_string())?.OpenExistingHeapFromAddress(memory) }
                .map_err(|e| format!("opening: {e}"))?;
            let order = [5usize, 0, 7, 2];
            let b = gpu.reserved((order.len() * PAGE) as u64, test == "tiles-address-cross").map_err(|e| format!("reserving: {e}"))?;
            let tiles: Vec<u32> = order.iter().map(|&p| p as u32).collect();
            gpu.map_tiles(&b, &heap, &tiles);
            let read = gpu.read(&b, (order.len() * PAGE) as u64).map_err(|e| format!("reading: {e}"))?;
            holds(&read, &order).map(|()| format!("tiles over pages {order:?} of an address heap read in order"))
        })();
        say(&test, r);
        return Ok(());
    }

    if test == "blocks" {
        // The streaming arena's blocks as allocations of their own, each a
        // heap with a buffer placed over it: what does making and freeing
        // them cost, in time and in memory? (Plain VirtualAlloc blocks: a
        // placeholder carved out of the arena's reservation is an
        // allocation of its own too.)
        for (kib, n) in [(64usize, 2000usize), (256, 1000), (1024, 300), (4096, 64)] {
            let bytes = kib << 10;
            let before = free_mib();
            let mut blocks = Vec::with_capacity(n);
            let mut open_ms = Vec::with_capacity(n);
            let mut failed = None;
            for i in 0..n {
                let memory = unsafe { VirtualAlloc(None, bytes, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
                if memory.is_null() {
                    failed = Some(format!("VirtualAlloc {i}"));
                    break;
                }
                // The loader's bytes: every page touched.
                unsafe { std::ptr::write_bytes(memory as *mut u8, (i & 0xff) as u8, bytes) };
                let t = std::time::Instant::now();
                let made = (|| -> Result<(ID3D12Heap, ID3D12Resource)> {
                    let heap: ID3D12Heap = unsafe { gpu.device.cast::<ID3D12Device3>()?.OpenExistingHeapFromAddress(memory)? };
                    let buffer = gpu.placed(&heap, 0, bytes as u64)?;
                    Ok((heap, buffer))
                })();
                open_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                match made {
                    Ok(made) => blocks.push((memory, made)),
                    Err(e) => {
                        failed = Some(format!("block {i}: {e}"));
                        unsafe { let _ = VirtualFree(memory, 0, MEM_RELEASE); }
                        break;
                    }
                }
            }
            // One GPU read of the last block, to have it resident.
            let read_ok = blocks.last().map(|(m, (_, b))| {
                gpu.read(b, bytes as u64).map(|r| r.iter().all(|&x| x == ((blocks.len() - 1) & 0xff) as u8)).unwrap_or(false)
                    && !m.is_null()
            });
            let held = free_mib();
            let t = std::time::Instant::now();
            let count = blocks.len();
            for (memory, made) in blocks.drain(..) {
                drop(made);
                unsafe { let _ = VirtualFree(memory, 0, MEM_RELEASE); }
            }
            let free_ms = t.elapsed().as_secs_f64() * 1000.0;
            open_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let mean = open_ms.iter().sum::<f64>() / open_ms.len().max(1) as f64;
            let p99 = open_ms.get(open_ms.len() * 99 / 100).copied().unwrap_or(0.0);
            let max = open_ms.last().copied().unwrap_or(0.0);
            say(
                &format!("blocks of {kib} KiB"),
                match failed {
                    Some(why) => Err(format!("{why} after {count}")),
                    None => Ok(format!(
                        "{count} blocks ({} MiB): heap and buffer {mean:.3} ms mean, p99 {p99:.3}, max {max:.3}; \
                         free RAM {before} -> {held} MiB with them ({} MiB of blocks); freeing all {free_ms:.1} ms; GPU read {}",
                        (count * bytes) >> 20, (count * bytes) >> 20, if read_ok == Some(true) { "ok" } else { "FAILED" }
                    )),
                },
            );
        }
        return Ok(());
    }

    if test == "big" || test == "big-reserved" {
        // Does a heap over a section as large as the title's (6.1 GiB at a
        // time) take the section's memory when opened or first used? The
        // section's pages are not touched: pagefile-backed, they take no
        // memory until they are.
        let size = copy_mib << 20;
        let kind = if test == "big" { SEC_COMMIT } else { SEC_RESERVE };
        let before = free_mib();
        let section = unsafe {
            CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE | kind, (size as u64 >> 32) as u32, size as u32, PCWSTR::null())?
        };
        let made = free_mib();
        let r = (|| -> std::result::Result<String, String> {
            let heap: ID3D12Heap = unsafe { gpu.device.cast::<ID3D12Device3>().map_err(|e| e.to_string())?.OpenExistingHeapFromFileMapping(section) }
                .map_err(|e| format!("opening: {e}"))?;
            std::thread::sleep(std::time::Duration::from_secs(2));
            let opened = free_mib();
            let b = gpu.placed(&heap, 0, PAGE as u64).map_err(|e| format!("placing: {e}"))?;
            let _ = gpu.read(&b, PAGE as u64).map_err(|e| format!("reading: {e}"))?;
            std::thread::sleep(std::time::Duration::from_secs(2));
            let used = free_mib();
            Ok(format!(
                "{copy_mib} MiB section: free RAM {before} MiB before, {made} made, {opened} with the heap open, {used} after a GPU read of one page"
            ))
        })();
        say(&test, r);
        unsafe { let _ = CloseHandle(section); }
        return Ok(());
    }

    if test == "address" {
        let r = (|| -> std::result::Result<String, String> {
            let bytes = 16 * PAGE;
            let memory = unsafe { VirtualAlloc(None, bytes, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
            if memory.is_null() {
                return Err("VirtualAlloc failed".into());
            }
            let heap: ID3D12Heap = unsafe { gpu.device.cast::<ID3D12Device3>().map_err(|e| e.to_string())?.OpenExistingHeapFromAddress(memory) }
                .map_err(|e| e.to_string())?;
            let d = unsafe { heap.GetDesc() };
            let b = gpu.placed(&heap, 0, bytes as u64).map_err(|e| format!("placing: {e}"))?;
            unsafe { std::ptr::write_bytes(memory as *mut u8, 0x5A, bytes) };
            let read = gpu.read(&b, bytes as u64).map_err(|e| format!("reading: {e}"))?;
            if read.iter().any(|&x| x != 0x5A) {
                return Err("the GPU did not read what the CPU wrote".into());
            }
            Ok(format!("{} KiB, flags {:#x}; a placed buffer reads it", d.SizeInBytes >> 10, d.Flags.0))
        })();
        say("heap from VirtualAlloc memory", r);
        return Ok(());
    }

    // The section, as xmem makes the title's physical pages: pagefile-backed,
    // committed whole. Page i holds pattern(i, word).
    let pages = (copy_mib * (1 << 20)).max(256 * PAGE) / PAGE;
    let size = pages * PAGE;
    let section = unsafe {
        CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE | SEC_COMMIT, (size as u64 >> 32) as u32, size as u32, PCWSTR::null())?
    };
    let view = unsafe { MapViewOfFile(section, FILE_MAP_ALL_ACCESS, 0, 0, size) };
    if view.Value.is_null() {
        return Err(Error::from_thread());
    }
    let cpu = unsafe { std::slice::from_raw_parts_mut(view.Value as *mut u32, size / 4) };
    for page in 0..pages {
        for w in 0..PAGE / 4 {
            cpu[page * PAGE / 4 + w] = pattern(page, w);
        }
    }
    let heap: ID3D12Heap = match unsafe { gpu.device.cast::<ID3D12Device3>()?.OpenExistingHeapFromFileMapping::<ID3D12Heap>(section) } {
        Ok(heap) => heap,
        Err(e) => {
            say("heap from the section", Err(format!("{e}")));
            return Ok(());
        }
    };
    let d = unsafe { heap.GetDesc() };
    println!(
        "heap from a {} MiB section: type {}, CPU page {}, pool {}, flags {:#x}",
        d.SizeInBytes >> 20, d.Properties.Type.0, d.Properties.CPUPageProperty.0, d.Properties.MemoryPoolPreference.0, d.Flags.0
    );

    let bytes = (copy_mib << 20) as u64;
    let result = (|| -> std::result::Result<String, String> {
        match test.as_str() {
            "placed" => {
                let b = gpu.placed(&heap, 5 * PAGE as u64, 3 * PAGE as u64).map_err(|e| format!("placing: {e}"))?;
                let read = gpu.read(&b, 3 * PAGE as u64).map_err(|e| format!("reading: {e}"))?;
                holds(&read, &[5, 6, 7]).map(|()| "a placed buffer reads pages 5-7 of the section".into())
            }
            "tiles" | "tiles-cross" => {
                let scattered = [7usize, 3, 100, 42, 255, 0];
                let b = gpu.reserved((scattered.len() * PAGE) as u64, test == "tiles-cross").map_err(|e| format!("reserving: {e}"))?;
                let tiles: Vec<u32> = scattered.iter().map(|&p| p as u32).collect();
                gpu.map_tiles(&b, &heap, &tiles);
                let read = gpu.read(&b, (scattered.len() * PAGE) as u64).map_err(|e| format!("reading: {e}"))?;
                holds(&read, &scattered).map(|()| format!("tiles over pages {scattered:?} read in order"))
            }
            "write" => {
                let b = gpu.placed(&heap, 9 * PAGE as u64, PAGE as u64).map_err(|e| format!("placing: {e}"))?;
                let up = gpu.buffer(PAGE as u64, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ).map_err(|e| e.to_string())?;
                let mut p: *mut c_void = std::ptr::null_mut();
                unsafe { up.Map(0, None, Some(&mut p)) }.map_err(|e| e.to_string())?;
                let words = unsafe { std::slice::from_raw_parts_mut(p as *mut u32, PAGE / 4) };
                for (i, w) in words.iter_mut().enumerate() {
                    *w = 0xC0DE_0000 | i as u32;
                }
                unsafe { up.Unmap(0, None) };
                gpu.begin().map_err(|e| e.to_string())?;
                unsafe { gpu.list.CopyBufferRegion(&b, 0, &up, 0, PAGE as u64) };
                gpu.submit_wait().map_err(|e| format!("copy: {e}"))?;
                for w in 0..PAGE / 4 {
                    let want = 0xC0DE_0000 | w as u32;
                    let got = unsafe { std::ptr::read_volatile(&cpu[9 * PAGE / 4 + w]) };
                    if got != want {
                        return Err(format!("word {w}: CPU sees {got:#010x}, GPU wrote {want:#010x}"));
                    }
                }
                // And a CPU write after it, read by the GPU.
                for w in 0..PAGE / 4 {
                    cpu[9 * PAGE / 4 + w] = pattern(9, w);
                }
                let read = gpu.read(&b, PAGE as u64).map_err(|e| format!("reading: {e}"))?;
                holds(&read, &[9]).map(|()| "a GPU write is seen by the CPU's view after the fence, and a CPU write after it by the GPU".into())
            }
            "speed" | "speed-tiles" => {
                let to = gpu.buffer(bytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON).map_err(|e| e.to_string())?;
                let card = gpu.buffer(bytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON).map_err(|e| e.to_string())?;
                let from = if test == "speed" {
                    gpu.placed(&heap, 0, bytes).map_err(|e| format!("placing: {e}"))?
                } else {
                    let tiled = gpu.reserved(bytes, true).map_err(|e| format!("reserving: {e}"))?;
                    let n = (bytes as usize / PAGE) as u32;
                    // Every other page first, then the rest: scattered, as a title's are.
                    let order: Vec<u32> = (0..n).step_by(2).chain((1..n).step_by(2)).collect();
                    gpu.map_tiles(&tiled, &heap, &order);
                    tiled
                };
                gpu.wait().map_err(|e| e.to_string())?;
                let gbs = |ms: f64| bytes as f64 / (ms / 1000.0) / 1e9;
                let card_ms = gpu.copy_ms(&card, &to, bytes, 9).map_err(|e| e.to_string())?;
                let section_ms = gpu.copy_ms(&from, &to, bytes, 9).map_err(|e| e.to_string())?;
                let back_ms = gpu.copy_ms(&to, &from, bytes, 9).map_err(|e| e.to_string())?;
                Ok(format!(
                    "{copy_mib} MiB: card to card {card_ms:.2} ms ({:.1} GB/s), section to card {section_ms:.2} ms ({:.1} GB/s), \
                     card to section {back_ms:.2} ms ({:.1} GB/s)",
                    gbs(card_ms), gbs(section_ms), gbs(back_ms)
                ))
            }
            _ => unreachable!(),
        }
    })();
    say(&test, result);
    unsafe {
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(section);
    }
    Ok(())
}
