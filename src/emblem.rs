// The Wayfarer's Folio emblem: a gold shield with ledger lines. Plain pixel
// arithmetic with no dependencies, so `build.rs` can include it too to make the
// program file's icon.

/// Premultiplied ARGB pixels, row by row from the top, `size` × `size`.
pub fn emblem(size: u32) -> Vec<u32> {
    const SAMPLES: u32 = 4; // per axis, for smooth edges
    let gold = [0xe3_u32, 0xb9, 0x5e];
    let ink = [0x1b_u32, 0x1e, 0x26];
    let n = size as f32;
    let mut out = Vec::with_capacity((size * size) as usize);
    for py in 0..size {
        for px in 0..size {
            let (mut cover, mut lit) = (0u32, 0u32);
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let x = (px as f32 + (sx as f32 + 0.5) / SAMPLES as f32) / n * 2.0 - 1.0;
                    let y = (py as f32 + (sy as f32 + 0.5) / SAMPLES as f32) / n;
                    let (inside, gilded) = shade(x, y);
                    cover += inside as u32;
                    lit += gilded as u32;
                }
            }
            let total = SAMPLES * SAMPLES;
            let a = cover * 255 / total;
            if cover == 0 {
                out.push(0);
                continue;
            }
            // Mix within the covered part, then premultiply.
            let mix = |c: usize| (gold[c] * lit + ink[c] * (cover - lit)) / cover * a / 255;
            out.push(a << 24 | mix(0) << 16 | mix(1) << 8 | mix(2));
        }
    }
    out
}

/// Half-width of a shield of the given scale at height `y` (0 = top).
fn half_width(y: f32, top: f32, bottom: f32, wide: f32) -> f32 {
    if y < top || y > bottom {
        return -1.0;
    }
    let t = (y - top) / (bottom - top);
    if t < 0.45 { wide } else { wide * (1.0 - ((t - 0.45) / 0.55).powf(1.6)).max(0.0).sqrt() }
}

/// Whether a point is on the emblem, and whether it is gold there.
fn shade(x: f32, y: f32) -> (bool, bool) {
    let outer = half_width(y, 0.04, 0.97, 0.86);
    if x.abs() > outer {
        return (false, false);
    }
    let inner = half_width(y, 0.15, 0.85, 0.62);
    if x.abs() > inner {
        return (true, true); // rim
    }
    // Three ledger lines, shorter towards the point.
    let lines = [(0.32, 0.42), (0.47, 0.42), (0.62, 0.3)];
    let ruled = lines.iter().any(|&(at, len)| (y - at).abs() < 0.045 && x.abs() < len);
    (true, ruled)
}
