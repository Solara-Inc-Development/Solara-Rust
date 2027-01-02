//! Phase 38 server optimization primitives:
//! - Branchless 4-lane SIMD-friendly (`[f64; 4]`) batch noise kernels (auto-vectorizes to SSE2/AVX2/NEON).
//! - Safe, zero-`unsafe`, cache-line padded lock-free bounded MPMC queue (`LockFreeU64Queue`).
//! - Reusable thread-local chunk encoding buffers (`with_chunk_encode_buffers`).
//! - Flat bit-packed lighting BFS queue scratchpad (`LightingScratch`).

use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// Packs a chunk coordinate pair `(x, z)` into a single `u64` for lock-free queue transport.
#[inline]
pub const fn pack_chunk_pos(x: i32, z: i32) -> u64 {
    ((x as u32 as u64) << 32) | (z as u32 as u64)
}

/// Unpacks a `u64` produced by [`pack_chunk_pos`] back into `(x, z)`.
#[inline]
pub const fn unpack_chunk_pos(packed: u64) -> (i32, i32) {
    ((packed >> 32) as i32, (packed & 0xFFFF_FFFF) as i32)
}

/// Packs a lighting BFS node `(x:4, ry:10, z:4, level:4)` into a compact `u32`.
#[inline]
pub const fn pack_light_node(x: u8, ry: u16, z: u8, level: u8) -> u32 {
    (x as u32 & 0xF)
        | ((z as u32 & 0xF) << 4)
        | ((ry as u32 & 0x3FF) << 8)
        | ((level as u32 & 0xF) << 18)
}

/// Unpacks a lighting BFS node packed with [`pack_light_node`].
#[inline]
pub const fn unpack_light_node(node: u32) -> (usize, usize, usize, u8) {
    (
        (node & 0xF) as usize,
        ((node >> 8) & 0x3FF) as usize,
        ((node >> 4) & 0xF) as usize,
        ((node >> 18) & 0xF) as u8,
    )
}

/// Reusable flat ring-buffer scratchpad for zero-allocation BFS lighting passes.
#[derive(Debug, Default)]
pub struct LightingScratch {
    pub sky_queue: Vec<u32>,
    pub block_queue: Vec<u32>,
}

impl LightingScratch {
    pub fn with_capacity(sky_cap: usize, block_cap: usize) -> Self {
        Self {
            sky_queue: Vec::with_capacity(sky_cap),
            block_queue: Vec::with_capacity(block_cap),
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.sky_queue.clear();
        self.block_queue.clear();
    }
}

/// Reusable section & wire packet serialization buffers for zero-alloc chunk encoding.
#[derive(Debug, Default)]
pub struct ChunkEncodeBuffers {
    pub section_buf: Vec<u8>,
    pub packet_buf: Vec<u8>,
}

impl ChunkEncodeBuffers {
    pub fn with_capacity() -> Self {
        Self {
            section_buf: Vec::with_capacity(8192),
            packet_buf: Vec::with_capacity(24 * 1024),
        }
    }
}

thread_local! {
    static TL_LIGHT_SCRATCH: RefCell<LightingScratch> =
        RefCell::new(LightingScratch::with_capacity(4096, 1024));
    static TL_ENCODE_BUFS: RefCell<ChunkEncodeBuffers> =
        RefCell::new(ChunkEncodeBuffers::with_capacity());
}

/// Borrows the thread-local zero-alloc lighting BFS scratchpad for the duration of `f`.
#[inline]
pub fn with_lighting_scratch<R>(f: impl FnOnce(&mut LightingScratch) -> R) -> R {
    TL_LIGHT_SCRATCH.with(|cell| {
        let mut guard = cell.borrow_mut();
        guard.clear();
        f(&mut guard)
    })
}

/// Borrows thread-local chunk encoding buffers for zero-alloc packet assembly.
#[inline]
pub fn with_chunk_encode_buffers<R>(f: impl FnOnce(&mut ChunkEncodeBuffers) -> R) -> R {
    TL_ENCODE_BUFS.with(|cell| {
        let mut guard = cell.borrow_mut();
        guard.section_buf.clear();
        guard.packet_buf.clear();
        f(&mut guard)
    })
}

/// Cache-line aligned atomic index to avoid false sharing between producers and consumers.
#[repr(align(64))]
struct CachePaddedUsize(AtomicUsize);

#[repr(align(64))]
struct QueueSlot {
    sequence: AtomicUsize,
    value: AtomicU64,
}

/// Pure-Rust, zero-`unsafe`, bounded lock-free Vyukov-style MPMC queue for `u64` region tokens.
///
/// Capacity is rounded up to the next power of two (minimum `2`). All operations are wait-free
/// on uncontended slots and lock-free under multi-core contention with zero `Mutex` usage.
pub struct LockFreeU64Queue {
    mask: usize,
    buffer: Box<[QueueSlot]>,
    enqueue_pos: CachePaddedUsize,
    dequeue_pos: CachePaddedUsize,
}

impl LockFreeU64Queue {
    pub fn with_capacity(min_cap: usize) -> Self {
        let cap = min_cap.max(2).next_power_of_two();
        let buffer: Vec<QueueSlot> = (0..cap)
            .map(|i| QueueSlot {
                sequence: AtomicUsize::new(i),
                value: AtomicU64::new(0),
            })
            .collect();
        Self {
            mask: cap - 1,
            buffer: buffer.into_boxed_slice(),
            enqueue_pos: CachePaddedUsize(AtomicUsize::new(0)),
            dequeue_pos: CachePaddedUsize(AtomicUsize::new(0)),
        }
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.mask + 1
    }

    /// Attempts to push `val` without blocking. Returns `false` if the queue is full.
    pub fn push(&self, val: u64) -> bool {
        let mut pos = self.enqueue_pos.0.load(Ordering::Relaxed);
        loop {
            let slot = &self.buffer[pos & self.mask];
            let seq = slot.sequence.load(Ordering::Acquire);
            let diff = seq as isize - pos as isize;
            if diff == 0 {
                match self.enqueue_pos.0.compare_exchange_weak(
                    pos,
                    pos.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        slot.value.store(val, Ordering::Relaxed);
                        slot.sequence.store(pos.wrapping_add(1), Ordering::Release);
                        return true;
                    }
                    Err(actual) => pos = actual,
                }
            } else if diff < 0 {
                return false;
            } else {
                pos = self.enqueue_pos.0.load(Ordering::Relaxed);
            }
        }
    }

    /// Attempts to pop a value without blocking. Returns `None` if the queue is empty.
    pub fn pop(&self) -> Option<u64> {
        let mut pos = self.dequeue_pos.0.load(Ordering::Relaxed);
        loop {
            let slot = &self.buffer[pos & self.mask];
            let seq = slot.sequence.load(Ordering::Acquire);
            let diff = seq as isize - pos.wrapping_add(1) as isize;
            if diff == 0 {
                match self.dequeue_pos.0.compare_exchange_weak(
                    pos,
                    pos.wrapping_add(1),
                    Ordering::Relaxed,
                    Ordering::Relaxed,
                ) {
                    Ok(_) => {
                        let val = slot.value.load(Ordering::Relaxed);
                        slot.sequence
                            .store(pos.wrapping_add(self.mask + 1), Ordering::Release);
                        return Some(val);
                    }
                    Err(actual) => pos = actual,
                }
            } else if diff < 0 {
                return None;
            } else {
                pos = self.dequeue_pos.0.load(Ordering::Relaxed);
            }
        }
    }

    /// Approximate queue length for telemetry and backpressure checks.
    #[inline]
    pub fn len_approx(&self) -> usize {
        let enq = self.enqueue_pos.0.load(Ordering::Relaxed);
        let deq = self.dequeue_pos.0.load(Ordering::Relaxed);
        enq.saturating_sub(deq).min(self.capacity())
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len_approx() == 0
    }
}

/// Reusable pool statistics tracker for zero-alloc packet buffer pools.
#[derive(Debug, Default)]
pub struct BufferPoolStats {
    pub reuses: AtomicU64,
    pub fresh_allocs: AtomicU64,
}

impl BufferPoolStats {
    pub const fn new() -> Self {
        Self {
            reuses: AtomicU64::new(0),
            fresh_allocs: AtomicU64::new(0),
        }
    }

    pub fn snapshot(&self) -> (u64, u64) {
        (
            self.reuses.load(Ordering::Relaxed),
            self.fresh_allocs.load(Ordering::Relaxed),
        )
    }
}

/// Branchless 4-lane SIMD-friendly hash returning values in `[-1.0, 1.0)`.
/// Exactly matches `terrain::hash3` per lane.
#[inline]
pub fn hash3_x4(seed: u64, x: [i32; 4], y: [i32; 4], z: [i32; 4]) -> [f64; 4] {
    const K1: u64 = 0x9E37_79B9_7F4A_7C15;
    const K2: u64 = 0xBF58_476D_1CE4_E5B9;
    const K3: u64 = 0x94D0_49BB_1331_11EB;
    const SCALE: f64 = 2.0 / ((1u64 << 53) as f64);

    let mut out = [0.0f64; 4];
    for i in 0..4 {
        let mut h = seed
            ^ (x[i] as i64 as u64).wrapping_mul(K1)
            ^ (y[i] as i64 as u64).wrapping_mul(K2)
            ^ (z[i] as i64 as u64).wrapping_mul(K3);
        h = (h ^ (h >> 30)).wrapping_mul(K2);
        h = (h ^ (h >> 27)).wrapping_mul(K3);
        h ^= h >> 31;
        out[i] = ((h >> 11) as f64) * SCALE - 1.0;
    }
    out
}

#[inline]
pub fn fade_x4(t: [f64; 4]) -> [f64; 4] {
    let mut out = [0.0f64; 4];
    for i in 0..4 {
        let v = t[i];
        out[i] = v * v * v * (v * (v * 6.0 - 15.0) + 10.0);
    }
    out
}

#[inline]
pub fn lerp_x4(a: [f64; 4], b: [f64; 4], t: [f64; 4]) -> [f64; 4] {
    [
        a[0] + t[0] * (b[0] - a[0]),
        a[1] + t[1] * (b[1] - a[1]),
        a[2] + t[2] * (b[2] - a[2]),
        a[3] + t[3] * (b[3] - a[3]),
    ]
}

/// Evaluates 4 independent 2D value-noise lanes in parallel (auto-vectorized `[f64; 4]`).
#[inline]
pub fn value_noise_2d_x4(seed: u64, x: [f64; 4], z: [f64; 4]) -> [f64; 4] {
    let mut xi = [0i32; 4];
    let mut zi = [0i32; 4];
    let mut xf_raw = [0.0f64; 4];
    let mut zf_raw = [0.0f64; 4];
    for i in 0..4 {
        let fx = x[i].floor();
        let fz = z[i].floor();
        xi[i] = fx as i32;
        zi[i] = fz as i32;
        xf_raw[i] = x[i] - fx;
        zf_raw[i] = z[i] - fz;
    }
    let xf = fade_x4(xf_raw);
    let zf = fade_x4(zf_raw);
    let xi1 = [
        xi[0].wrapping_add(1),
        xi[1].wrapping_add(1),
        xi[2].wrapping_add(1),
        xi[3].wrapping_add(1),
    ];
    let zi1 = [
        zi[0].wrapping_add(1),
        zi[1].wrapping_add(1),
        zi[2].wrapping_add(1),
        zi[3].wrapping_add(1),
    ];
    let y0 = [0i32; 4];

    let v00 = hash3_x4(seed, xi, y0, zi);
    let v10 = hash3_x4(seed, xi1, y0, zi);
    let v01 = hash3_x4(seed, xi, y0, zi1);
    let v11 = hash3_x4(seed, xi1, y0, zi1);

    lerp_x4(lerp_x4(v00, v10, xf), lerp_x4(v01, v11, xf), zf)
}

/// Evaluates 4 independent 3D value-noise lanes in parallel (exact per-lane match to `value_noise_3d`).
#[inline]
pub fn value_noise_3d_x4(seed: u64, x: [f64; 4], y: [f64; 4], z: [f64; 4]) -> [f64; 4] {
    let mut xi = [0i32; 4];
    let mut yi = [0i32; 4];
    let mut zi = [0i32; 4];
    let mut xf_raw = [0.0f64; 4];
    let mut yf_raw = [0.0f64; 4];
    let mut zf_raw = [0.0f64; 4];
    for i in 0..4 {
        let fx = x[i].floor();
        let fy = y[i].floor();
        let fz = z[i].floor();
        xi[i] = fx as i32;
        yi[i] = fy as i32;
        zi[i] = fz as i32;
        xf_raw[i] = x[i] - fx;
        yf_raw[i] = y[i] - fy;
        zf_raw[i] = z[i] - fz;
    }
    let xf = fade_x4(xf_raw);
    let yf = fade_x4(yf_raw);
    let zf = fade_x4(zf_raw);
    let xi1 = [
        xi[0].wrapping_add(1),
        xi[1].wrapping_add(1),
        xi[2].wrapping_add(1),
        xi[3].wrapping_add(1),
    ];
    let yi1 = [
        yi[0].wrapping_add(1),
        yi[1].wrapping_add(1),
        yi[2].wrapping_add(1),
        yi[3].wrapping_add(1),
    ];
    let zi1 = [
        zi[0].wrapping_add(1),
        zi[1].wrapping_add(1),
        zi[2].wrapping_add(1),
        zi[3].wrapping_add(1),
    ];

    let c000 = hash3_x4(seed, xi, yi, zi);
    let c100 = hash3_x4(seed, xi1, yi, zi);
    let c010 = hash3_x4(seed, xi, yi1, zi);
    let c110 = hash3_x4(seed, xi1, yi1, zi);
    let c001 = hash3_x4(seed, xi, yi, zi1);
    let c101 = hash3_x4(seed, xi1, yi, zi1);
    let c011 = hash3_x4(seed, xi, yi1, zi1);
    let c111 = hash3_x4(seed, xi1, yi1, zi1);

    let x00 = lerp_x4(c000, c100, xf);
    let x10 = lerp_x4(c010, c110, xf);
    let x01 = lerp_x4(c001, c101, xf);
    let x11 = lerp_x4(c011, c111, xf);

    lerp_x4(lerp_x4(x00, x10, yf), lerp_x4(x01, x11, yf), zf)
}

/// Evaluates 4-lane fractional Brownian motion in lockstep.
#[inline]
pub fn fbm_2d_x4(seed: u64, mut x: [f64; 4], mut z: [f64; 4], octaves: usize) -> [f64; 4] {
    let mut sum = [0.0f64; 4];
    let mut amp = 0.5;
    let mut norm = 0.0;
    for oct in 0..octaves {
        let n = value_noise_2d_x4(seed.wrapping_add(oct as u64 * 1013), x, z);
        for i in 0..4 {
            sum[i] += amp * n[i];
            x[i] *= 2.03;
            z[i] *= 2.03;
        }
        norm += amp;
        amp *= 0.5;
    }
    if norm == 0.0 {
        return [0.0; 4];
    }
    let inv = 1.0 / norm;
    [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::thread;

    #[test]
    fn lock_free_queue_handles_mpmc_contention_without_loss() {
        let q = Arc::new(LockFreeU64Queue::with_capacity(256));
        let producers = 4;
        let items_per_producer = 500;
        let total = producers * items_per_producer;

        let mut handles = Vec::new();
        for p in 0..producers {
            let qp = Arc::clone(&q);
            handles.push(thread::spawn(move || {
                for i in 0..items_per_producer {
                    let val = (p as u64) * 10_000 + i as u64 + 1;
                    while !qp.push(val) {
                        std::hint::spin_loop();
                    }
                }
            }));
        }

        let collected = Arc::new(AtomicUsize::new(0));
        let mut consumers = Vec::new();
        for _ in 0..4 {
            let qc = Arc::clone(&q);
            let cnt = Arc::clone(&collected);
            consumers.push(thread::spawn(move || {
                while cnt.load(Ordering::Relaxed) < total {
                    if qc.pop().is_some() {
                        cnt.fetch_add(1, Ordering::Relaxed);
                    } else {
                        std::hint::spin_loop();
                    }
                }
            }));
        }

        for h in handles {
            h.join().expect("producer join");
        }
        for h in consumers {
            h.join().expect("consumer join");
        }
        assert_eq!(collected.load(Ordering::Relaxed), total);
        assert!(q.pop().is_none());
    }

    #[test]
    fn pack_unpack_helpers_round_trip() {
        let p = pack_chunk_pos(-42, 1337);
        assert_eq!(unpack_chunk_pos(p), (-42, 1337));

        let n = pack_light_node(13, 319, 7, 15);
        assert_eq!(unpack_light_node(n), (13, 319, 7, 15));
    }

    #[test]
    fn simd_batch_noise_is_bounded_and_deterministic() {
        let xs = [0.1, 1.7, -4.3, 12.9];
        let zs = [2.2, -3.5, 8.1, 0.4];
        let a = fbm_2d_x4(0x1234_5678, xs, zs, 4);
        let b = fbm_2d_x4(0x1234_5678, xs, zs, 4);
        assert_eq!(a, b);
        for v in a {
            assert!((-1.0..=1.0).contains(&v));
        }
        let n3 = value_noise_3d_x4(0xCAFE, xs, [0.5, 1.5, 2.5, 3.5], zs);
        for v in n3 {
            assert!((-1.0..=1.0).contains(&v));
        }
        assert_eq!(fbm_2d_x4(1, xs, zs, 0), [0.0; 4]);
    }
}
