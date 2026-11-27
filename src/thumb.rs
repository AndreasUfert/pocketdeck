//! Decodes a JPEG thumbnail into an 8-bit grayscale image that fits a box (aspect kept).

use anyhow::{bail, Result};
use std::path::Path;

pub struct Gray {
    pub width: usize,
    pub height: usize,
    /// Row-major, one byte per pixel, 0 = black.
    pub pixels: Vec<u8>,
}

pub fn load_gray(path: &Path, max_w: usize, max_h: usize) -> Result<Gray> {
    let file = std::io::BufReader::new(std::fs::File::open(path)?);
    let mut dec = jpeg_decoder::Decoder::new(file);
    let data = dec.decode()?;
    let info = dec.info().ok_or_else(|| anyhow::anyhow!("no JPEG info"))?;
    let (sw, sh) = (info.width as usize, info.height as usize);
    let luma: Vec<u8> = match info.pixel_format {
        jpeg_decoder::PixelFormat::L8 => data,
        jpeg_decoder::PixelFormat::RGB24 => data
            .chunks_exact(3)
            .map(|p| ((p[0] as u32 * 299 + p[1] as u32 * 587 + p[2] as u32 * 114) / 1000) as u8)
            .collect(),
        other => bail!("unsupported JPEG pixel format {other:?}"),
    };
    if sw == 0 || sh == 0 {
        bail!("empty JPEG");
    }

    // Fit into the box, never upscale.
    let scale = (max_w as f32 / sw as f32).min(max_h as f32 / sh as f32).min(1.0);
    let (dw, dh) = (
        ((sw as f32 * scale).round() as usize).max(1),
        ((sh as f32 * scale).round() as usize).max(1),
    );

    // Box filter: average all source pixels that fall into each target pixel.
    let mut pixels = vec![0u8; dw * dh];
    for y in 0..dh {
        let (y0, y1) = (y * sh / dh, ((y + 1) * sh / dh).max(y * sh / dh + 1));
        for x in 0..dw {
            let (x0, x1) = (x * sw / dw, ((x + 1) * sw / dw).max(x * sw / dw + 1));
            let mut sum = 0u32;
            for sy in y0..y1 {
                for sx in x0..x1 {
                    sum += luma[sy * sw + sx] as u32;
                }
            }
            pixels[y * dw + x] = (sum / ((y1 - y0) * (x1 - x0)) as u32) as u8;
        }
    }
    Ok(Gray { width: dw, height: dh, pixels })
}
