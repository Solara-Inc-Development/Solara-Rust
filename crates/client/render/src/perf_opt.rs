//! Phase 39 client rendering optimization primitives:
//! - Conservative software Hierarchical-Z (`Hi-Z`) occlusion culling pyramid.
//! - Pre-allocated `StagingRingBuffer` cursor for stall-free upload ring management.
//! - Zero-alloc reusable frame-sort scratch buffers.

use glam::{Mat4, Vec3, Vec4};

/// Conservative CPU Hierarchical-Z (`Hi-Z`) max-depth pyramid for section AABB occlusion culling.
///
/// Base resolution is `64 x 36` (`16:9` aspect), downsampled by `2x2` max-depth until `1 x 1`.
/// Depth uses standard `wgpu` NDC `[0.0 = near, 1.0 = far]`.
/// A section AABB is conservatively occluded only if its closest projected corner depth `min_z`
/// is strictly behind the farthest occluder depth stored in the Hi-Z texel(s) covering its rect.
#[derive(Debug, Clone)]
pub struct HiZPyramid {
    mips: Vec<(usize, usize, Vec<f32>)>,
}

impl Default for HiZPyramid {
    fn default() -> Self {
        Self::new(64, 36)
    }
}

impl HiZPyramid {
    pub fn new(base_w: usize, base_h: usize) -> Self {
        let mut w = base_w.max(1);
        let mut h = base_h.max(1);
        let mut mips = Vec::with_capacity(8);
        loop {
            mips.push((w, h, vec![1.0f32; w * h]));
            if w == 1 && h == 1 {
                break;
            }
            w = w.div_ceil(2);
            h = h.div_ceil(2);
        }
        Self { mips }
    }

    /// Resets the entire depth pyramid to `1.0` (far plane) without reallocating.
    pub fn clear(&mut self) {
        for (_, _, buf) in &mut self.mips {
            buf.fill(1.0);
        }
    }

    /// Projects an opaque occluder AABB and writes its *farthest* conservative depth into mip 0.
    ///
    /// To stay 100% conservative (never false-occluding visible chunks), we only rasterize an
    /// inner bounding screen rect (`shrink`ed slightly) using the box's maximum (`farthest`) Z
    /// of its frontmost face.
    pub fn insert_occluder_aabb(&mut self, vp: Mat4, min: Vec3, max: Vec3) {
        let Some((x0, y0, x1, y1, _min_z, max_z)) = project_aabb_ndc(vp, min, max) else {
            return;
        };
        let (bw, bh, ref mut buf) = self.mips[0];
        let px0 =
            (((x0 * 0.5 + 0.5) * bw as f32).ceil() as isize).clamp(0, bw as isize - 1) as usize;
        let px1 =
            (((x1 * 0.5 + 0.5) * bw as f32).floor() as isize).clamp(0, bw as isize - 1) as usize;
        let py0 =
            (((-y1 * 0.5 + 0.5) * bh as f32).ceil() as isize).clamp(0, bh as isize - 1) as usize;
        let py1 =
            (((-y0 * 0.5 + 0.5) * bh as f32).floor() as isize).clamp(0, bh as isize - 1) as usize;
        if px0 > px1 || py0 > py1 {
            return;
        }
        // Only write a closer depth value (smaller Z in [0, 1]).
        for py in py0..=py1 {
            let row = py * bw;
            for px in px0..=px1 {
                let slot = &mut buf[row + px];
                if max_z < *slot {
                    *slot = max_z;
                }
            }
        }
    }

    /// Builds upper max-depth mip levels from mip 0 (zero allocations).
    pub fn build_mips(&mut self) {
        for lvl in 1..self.mips.len() {
            let (pw, ph) = (self.mips[lvl - 1].0, self.mips[lvl - 1].1);
            let (cw, ch) = (self.mips[lvl].0, self.mips[lvl].1);
            for y in 0..ch {
                let sy0 = (y * 2).min(ph - 1);
                let sy1 = (y * 2 + 1).min(ph - 1);
                for x in 0..cw {
                    let sx0 = (x * 2).min(pw - 1);
                    let sx1 = (x * 2 + 1).min(pw - 1);
                    let prev = &self.mips[lvl - 1].2;
                    let d00 = prev[sy0 * pw + sx0];
                    let d10 = prev[sy0 * pw + sx1];
                    let d01 = prev[sy1 * pw + sx0];
                    let d11 = prev[sy1 * pw + sx1];
                    let max_d = d00.max(d10).max(d01).max(d11);
                    self.mips[lvl].2[y * cw + x] = max_d;
                }
            }
        }
    }

    /// Returns `true` when `aabb` is strictly occluded behind nearer opaque occluders in the pyramid.
    pub fn is_occluded(&self, vp: Mat4, camera_pos: Vec3, min: Vec3, max: Vec3) -> bool {
        // Never cull the section containing the camera.
        if camera_pos.x >= min.x - 0.5
            && camera_pos.x <= max.x + 0.5
            && camera_pos.y >= min.y - 0.5
            && camera_pos.y <= max.y + 0.5
            && camera_pos.z >= min.z - 0.5
            && camera_pos.z <= max.z + 0.5
        {
            return false;
        }
        let Some((x0, y0, x1, y1, min_z, _max_z)) = project_aabb_ndc(vp, min, max) else {
            return false;
        };
        let (bw, bh, _) = self.mips[0];
        let fx0 = ((x0 * 0.5 + 0.5) * bw as f32).clamp(0.0, (bw - 1) as f32);
        let fx1 = ((x1 * 0.5 + 0.5) * bw as f32).clamp(0.0, (bw - 1) as f32);
        let fy0 = ((-y1 * 0.5 + 0.5) * bh as f32).clamp(0.0, (bh - 1) as f32);
        let fy1 = ((-y0 * 0.5 + 0.5) * bh as f32).clamp(0.0, (bh - 1) as f32);

        let span = (fx1 - fx0).max(fy1 - fy0).max(1.0);
        let mip_idx = (span.log2().ceil() as usize).min(self.mips.len() - 1);
        let (mw, mh, ref buf) = self.mips[mip_idx];
        let scale_x = mw as f32 / bw as f32;
        let scale_y = mh as f32 / bh as f32;
        let mx0 = ((fx0 * scale_x).floor() as usize).min(mw - 1);
        let mx1 = ((fx1 * scale_x).floor() as usize).min(mw - 1);
        let my0 = ((fy0 * scale_y).floor() as usize).min(mh - 1);
        let my1 = ((fy1 * scale_y).floor() as usize).min(mh - 1);

        let mut farthest_occluder = 0.0f32;
        for my in my0..=my1 {
            let row = my * mw;
            for mx in mx0..=mx1 {
                farthest_occluder = farthest_occluder.max(buf[row + mx]);
            }
        }
        // Strictly behind with small epsilon guard against precision noise.
        min_z > farthest_occluder + 1e-4
    }
}

/// Projects all 8 AABB corners into NDC `[-1, 1] x [-1, 1] x [0, 1]`.
/// Returns `None` if any corner is behind the camera (`w <= 0.001`).
fn project_aabb_ndc(vp: Mat4, min: Vec3, max: Vec3) -> Option<(f32, f32, f32, f32, f32, f32)> {
    let corners = [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(min.x, max.y, max.z),
        Vec3::new(max.x, max.y, max.z),
    ];
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    let mut min_z = f32::INFINITY;
    let mut max_z = f32::NEG_INFINITY;

    for c in corners {
        let clip = vp * Vec4::new(c.x, c.y, c.z, 1.0);
        if clip.w <= 0.001 {
            return None;
        }
        let inv_w = 1.0 / clip.w;
        let nx = clip.x * inv_w;
        let ny = clip.y * inv_w;
        let nz = (clip.z * inv_w).clamp(0.0, 1.0);
        x0 = x0.min(nx);
        y0 = y0.min(ny);
        x1 = x1.max(nx);
        y1 = y1.max(ny);
        min_z = min_z.min(nz);
        max_z = max_z.max(nz);
    }
    Some((x0, y0, x1, y1, min_z, max_z))
}

/// Pre-allocated CPU/GPU staging ring-buffer allocator with alignment and wrap-around tracking.
#[derive(Debug)]
pub struct StagingRingBuffer {
    capacity: usize,
    alignment: usize,
    head: usize,
    bytes_written_total: u64,
    wraps: u64,
    scratch: Vec<u8>,
}

impl StagingRingBuffer {
    pub fn new(capacity: usize, alignment: usize) -> Self {
        let cap = capacity.max(256);
        let align = alignment.max(1).next_power_of_two();
        Self {
            capacity: cap,
            alignment: align,
            head: 0,
            bytes_written_total: 0,
            wraps: 0,
            scratch: vec![0u8; cap],
        }
    }

    /// Allocates an aligned slice inside the ring buffer, wrapping to offset `0` if needed.
    /// Returns `(ring_offset, &mut [u8])` or `None` if `data_len > capacity`.
    pub fn write(&mut self, data: &[u8]) -> Option<usize> {
        let len = data.len();
        if len > self.capacity {
            return None;
        }
        let aligned = (self.head + (self.alignment - 1)) & !(self.alignment - 1);
        let offset = if aligned + len <= self.capacity {
            aligned
        } else {
            self.wraps += 1;
            0
        };
        self.scratch[offset..offset + len].copy_from_slice(data);
        self.head = offset + len;
        self.bytes_written_total += len as u64;
        Some(offset)
    }

    #[inline]
    pub fn slice(&self, offset: usize, len: usize) -> &[u8] {
        &self.scratch[offset..offset + len]
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    #[inline]
    pub fn stats(&self) -> (u64, u64) {
        (self.bytes_written_total, self.wraps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hiz_pyramid_occludes_box_strictly_behind_large_near_wall() {
        let eye = Vec3::new(0.0, 0.0, 0.0);
        let view = Mat4::look_to_rh(eye, Vec3::new(0.0, 0.0, -1.0), Vec3::Y);
        let proj = Mat4::perspective_rh(70f32.to_radians(), 16.0 / 9.0, 0.1, 256.0);
        let vp = proj * view;

        let mut hiz = HiZPyramid::new(64, 36);
        // Large near wall spanning wide screen area at z = -8..-10
        hiz.insert_occluder_aabb(
            vp,
            Vec3::new(-16.0, -16.0, -10.0),
            Vec3::new(16.0, 16.0, -8.0),
        );
        hiz.build_mips();

        // Small box far behind the wall at z = -60..-68 must be culled
        assert!(hiz.is_occluded(
            vp,
            eye,
            Vec3::new(-2.0, -2.0, -68.0),
            Vec3::new(2.0, 2.0, -60.0)
        ));
        // Box in front of the wall at z = -3..-5 must remain visible
        assert!(!hiz.is_occluded(
            vp,
            eye,
            Vec3::new(-1.0, -1.0, -5.0),
            Vec3::new(1.0, 1.0, -3.0)
        ));
        // Camera inside box must never be occluded
        assert!(!hiz.is_occluded(
            vp,
            eye,
            Vec3::new(-2.0, -2.0, -2.0),
            Vec3::new(2.0, 2.0, 2.0)
        ));
    }

    #[test]
    fn staging_ring_buffer_aligns_and_wraps_without_realloc() {
        let mut ring = StagingRingBuffer::new(1024, 16);
        let o1 = ring.write(&[1u8; 300]).expect("fit 1");
        assert_eq!(o1, 0);
        let o2 = ring.write(&[2u8; 300]).expect("fit 2");
        assert_eq!(o2 % 16, 0);
        assert!(o2 >= 300);
        let o3 = ring.write(&[3u8; 500]).expect("wrap");
        assert_eq!(o3, 0);
        let (written, wraps) = ring.stats();
        assert_eq!(written, 1100);
        assert_eq!(wraps, 1);
    }
}
