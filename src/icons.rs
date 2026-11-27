//! UI icons drawn in code (8-bit grayscale, white background), so they are ours to publish.
//! Shapes are defined as signed-distance-like coverage tests and anti-aliased by supersampling.

use crate::thumb::Gray;
use std::f32::consts::PI;

const SS: usize = 4; // supersampling per axis

fn render(size: usize, inside: impl Fn(f32, f32) -> bool) -> Gray {
    let mut pixels = vec![255u8; size * size];
    for y in 0..size {
        for x in 0..size {
            let mut hits = 0;
            for sy in 0..SS {
                for sx in 0..SS {
                    // Normalised coordinates -1..1, y down.
                    let fx = ((x * SS + sx) as f32 + 0.5) / (size * SS) as f32 * 2.0 - 1.0;
                    let fy = ((y * SS + sy) as f32 + 0.5) / (size * SS) as f32 * 2.0 - 1.0;
                    if inside(fx, fy) {
                        hits += 1;
                    }
                }
            }
            let cover = hits as f32 / (SS * SS) as f32;
            pixels[y * size + x] = (255.0 * (1.0 - cover)).round() as u8;
        }
    }
    Gray { width: size, height: size, pixels }
}

/// Distance from point p to the segment a-b.
fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
}

/// Magnifying glass: ring at the upper left, handle towards the lower right.
pub fn magnifier(size: usize) -> Gray {
    render(size, |x, y| {
        let (cx, cy, r, w) = (-0.18, -0.18, 0.52, 0.13);
        let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
        let ring = (d - r).abs() < w / 2.0 + 0.02;
        let k = r * std::f32::consts::FRAC_1_SQRT_2;
        let handle = seg_dist(x, y, cx + k, cy + k, 0.82, 0.82) < 0.11;
        ring || handle
    })
}

/// Gear: ring with 8 teeth and a hole.
pub fn gear(size: usize) -> Gray {
    render(size, |x, y| {
        let d = (x * x + y * y).sqrt();
        let a = y.atan2(x);
        let teeth = 8.0;
        // Angular position inside one tooth period, 0 at a tooth centre.
        let phase = ((a / (2.0 * PI) * teeth).rem_euclid(1.0) - 0.5).abs();
        let tooth = phase > 0.22 && d < 0.94;
        let body = d < 0.70;
        let hole = d < 0.30;
        (body || tooth) && !hole
    })
}

/// Five-pointed star, filled (favourite).
pub fn star(size: usize) -> Gray {
    // Ten corners alternating between tip (radius 1.0) and notch (0.42), first tip at the top;
    // shifted down a little so the star sits in the middle of its box.
    let pts: Vec<(f32, f32)> = (0..10)
        .map(|i| {
            let r = if i % 2 == 0 { 1.0 } else { 0.42 };
            let a = i as f32 * PI / 5.0;
            (r * a.sin(), -r * a.cos() + 0.08)
        })
        .collect();
    render(size, |x, y| {
        // Even-odd ray casting.
        let mut inside = false;
        let mut j = pts.len() - 1;
        for i in 0..pts.len() {
            let ((xi, yi), (xj, yj)) = (pts[i], pts[j]);
            if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                inside = !inside;
            }
            j = i;
        }
        inside
    })
}

/// Cross (to clear the search).
pub fn cross(size: usize) -> Gray {
    render(size, |x, y| {
        seg_dist(x, y, -0.6, -0.6, 0.6, 0.6) < 0.1 || seg_dist(x, y, -0.6, 0.6, 0.6, -0.6) < 0.1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prints an icon as ASCII art for a quick look: cargo test -- --nocapture
    fn ascii(g: &Gray) -> String {
        let mut s = String::new();
        for y in 0..g.height {
            for x in 0..g.width {
                let p = g.pixels[y * g.width + x];
                s.push(if p < 80 { '#' } else if p < 200 { '+' } else { '.' });
            }
            s.push('\n');
        }
        s
    }

    #[test]
    fn icons_have_ink() {
        for (name, g) in [("magnifier", magnifier(24)), ("gear", gear(24)), ("cross", cross(16)), ("star", star(24))] {
            println!("{name}\n{}", ascii(&g));
            let dark = g.pixels.iter().filter(|&&p| p < 128).count();
            assert!(dark > g.pixels.len() / 10, "{name} too light");
            assert!(dark < g.pixels.len() * 7 / 10, "{name} too dark");
        }
    }
}
