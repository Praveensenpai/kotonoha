use super::pgs::{CompositionObject, ObjectBuffer, PaletteEntry};
use std::collections::HashMap;

const PADDING_PX: usize = 20;
const MAX_PGS_DIM: usize = 4096;
const MAX_PGS_PIXELS: usize = 1920 * 1080 * 2;

pub(super) struct CueImage {
    pub width: u16,
    pub height: u16,
    pub pgm_bytes: Vec<u8>,
    pub bitmap_hash: u64,
}

pub(super) struct DecodedBitmap {
    pub width: u16,
    pub height: u16,
    pub pixels: Vec<u8>,
}

pub(super) fn compose_cue_image(
    comp_objects: &[CompositionObject],
    palette: &[PaletteEntry; 256],
    objects: &HashMap<u16, ObjectBuffer>,
) -> Option<CueImage> {
    let parts = collect_rendered_parts(comp_objects, objects);
    if parts.is_empty() {
        return None;
    }

    let (min_x, min_y, canvas_w, canvas_h) = compute_canvas_bounds(&parts)?;
    if canvas_w > MAX_PGS_DIM
        || canvas_h > MAX_PGS_DIM
        || canvas_w.saturating_mul(canvas_h) > MAX_PGS_PIXELS
    {
        return None;
    }
    let mut canvas = vec![0u8; canvas_w * canvas_h];
    for (x, y, bmp) in &parts {
        blit_bitmap(&mut canvas, canvas_w, x - min_x, y - min_y, bmp);
    }

    let (gray, tight_w, tight_h) = binarize_for_ocr(&canvas, canvas_w, canvas_h, palette)?;
    let (scaled, out_w, out_h) = normalize_scale_for_ocr(&gray, tight_w, tight_h);
    let (pgm_bytes, padded_w, padded_h) = encode_padded_pgm(&scaled, out_w, out_h);

    Some(CueImage {
        width: padded_w as u16,
        height: padded_h as u16,
        pgm_bytes,
        bitmap_hash: fnv1a_hash(&scaled),
    })
}

fn collect_rendered_parts(
    comp_objects: &[CompositionObject],
    objects: &HashMap<u16, ObjectBuffer>,
) -> Vec<(u16, u16, DecodedBitmap)> {
    let mut parts = Vec::with_capacity(comp_objects.len());
    for obj in comp_objects {
        let Some(buf) = objects.get(&obj.object_id) else {
            continue;
        };
        if !buf.complete || buf.width == 0 || buf.height == 0 {
            continue;
        }
        let decoded = decode_rle_bitmap(buf.width, buf.height, &buf.rle_data);
        let bitmap = apply_crop(decoded, obj.crop);
        if bitmap.width > 0 && bitmap.height > 0 {
            parts.push((obj.x, obj.y, bitmap));
        }
    }
    parts
}

fn compute_canvas_bounds(parts: &[(u16, u16, DecodedBitmap)]) -> Option<(u16, u16, usize, usize)> {
    let min_x = parts.iter().map(|(x, _, _)| *x).min()?;
    let min_y = parts.iter().map(|(_, y, _)| *y).min()?;
    let max_x = parts
        .iter()
        .map(|(x, _, b)| x.saturating_add(b.width))
        .max()?;
    let max_y = parts
        .iter()
        .map(|(_, y, b)| y.saturating_add(b.height))
        .max()?;
    let w = max_x.saturating_sub(min_x) as usize;
    let h = max_y.saturating_sub(min_y) as usize;
    (w > 0 && h > 0).then_some((min_x, min_y, w, h))
}

fn blit_bitmap(canvas: &mut [u8], canvas_w: usize, dx: u16, dy: u16, bmp: &DecodedBitmap) {
    let bw = bmp.width as usize;
    let bh = bmp.height as usize;
    for row in 0..bh {
        let dst_y = dy as usize + row;
        for col in 0..bw {
            let val = bmp.pixels[row * bw + col];
            if val != 0 {
                canvas[dst_y * canvas_w + (dx as usize + col)] = val;
            }
        }
    }
}

fn apply_crop(bmp: DecodedBitmap, crop: Option<(u16, u16, u16, u16)>) -> DecodedBitmap {
    let Some((cx, cy, cw, ch)) = crop else {
        return bmp;
    };
    let cw = cw.min(bmp.width.saturating_sub(cx));
    let ch = ch.min(bmp.height.saturating_sub(cy));
    if cw == 0 || ch == 0 {
        return DecodedBitmap {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
    }
    let mut pixels = Vec::with_capacity(cw as usize * ch as usize);
    for row in 0..ch as usize {
        let start = (cy as usize + row) * bmp.width as usize + cx as usize;
        pixels.extend_from_slice(&bmp.pixels[start..start + cw as usize]);
    }
    DecodedBitmap {
        width: cw,
        height: ch,
        pixels,
    }
}

pub(super) fn decode_rle_bitmap(width: u16, height: u16, rle: &[u8]) -> DecodedBitmap {
    let w = width as usize;
    let h = height as usize;
    if w == 0
        || h == 0
        || w > MAX_PGS_DIM
        || h > MAX_PGS_DIM
        || w.saturating_mul(h) > MAX_PGS_PIXELS
    {
        return DecodedBitmap {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        };
    }
    let mut pixels = vec![0u8; w * h];
    let (mut x, mut y, mut i) = (0usize, 0usize, 0usize);

    while i < rle.len() && y < h {
        let b = rle[i];
        i += 1;
        if b != 0 {
            if x < w {
                pixels[y * w + x] = b;
            }
            x += 1;
            continue;
        }
        let Some(&c) = rle.get(i) else {
            break;
        };
        i += 1;
        if c == 0 {
            x = 0;
            y += 1;
            continue;
        }
        let (run_len, color) = decode_rle_run(c, rle, &mut i);
        let fill_end = (x + run_len).min(w);
        if color != 0 && x < w {
            pixels[y * w + x..y * w + fill_end].fill(color);
        }
        x += run_len;
    }

    DecodedBitmap {
        width,
        height,
        pixels,
    }
}

fn decode_rle_run(code: u8, rle: &[u8], idx: &mut usize) -> (usize, u8) {
    let is_long = (code & 0x40) != 0;
    let has_color = (code & 0x80) != 0;
    let base = (code & 0x3F) as usize;

    let run_len = if is_long {
        let low = rle.get(*idx).copied().unwrap_or(0) as usize;
        *idx += usize::from(*idx < rle.len());
        (base << 8) | low
    } else {
        base
    };

    let color = if has_color {
        let c = rle.get(*idx).copied().unwrap_or(0);
        *idx += usize::from(*idx < rle.len());
        c
    } else {
        0
    };

    (run_len, color)
}

fn binarize_for_ocr(
    indices: &[u8],
    width: usize,
    height: usize,
    palette: &[PaletteEntry; 256],
) -> Option<(Vec<u8>, usize, usize)> {
    let max_y = indices
        .iter()
        .map(|&idx| palette[idx as usize])
        .filter(|entry| entry.alpha >= 64)
        .map(|entry| entry.y)
        .max()?;
    if max_y < 64 {
        return None;
    }

    let low = (max_y as f32 * 0.35).max(58.0);
    let high = (max_y as f32 * 0.72).max(low + 1.0);
    let mut bounds = (width, 0usize, height, 0usize);
    let mut gray = vec![255u8; width * height];

    for y in 0..height {
        for x in 0..width {
            let entry = palette[indices[y * width + x] as usize];
            if entry.alpha < 64 || (entry.y as f32) <= low {
                continue;
            }
            let norm = ((entry.y as f32 - low) / (high - low)).clamp(0.0, 1.0);
            let alpha_weight = (entry.alpha as f32 / 255.0).clamp(0.0, 1.0);
            let val = (255.0 * (1.0 - norm * alpha_weight)).round() as u8;
            gray[y * width + x] = val;
            if val < 200 {
                bounds = (
                    bounds.0.min(x),
                    bounds.1.max(x),
                    bounds.2.min(y),
                    bounds.3.max(y),
                );
            }
        }
    }

    if bounds.0 > bounds.1 || bounds.2 > bounds.3 {
        return None;
    }

    let (tw, th) = (bounds.1 - bounds.0 + 1, bounds.3 - bounds.2 + 1);
    let mut cropped = Vec::with_capacity(tw * th);
    for y in bounds.2..=bounds.3 {
        let start = y * width + bounds.0;
        cropped.extend_from_slice(&gray[start..start + tw]);
    }
    Some((cropped, tw, th))
}

fn normalize_scale_for_ocr(gray: &[u8], width: usize, height: usize) -> (Vec<u8>, usize, usize) {
    let scale = if height < 36 && width < 200 {
        2.0f32
    } else if width >= 220 && height >= 48 {
        0.55f32
    } else {
        return (gray.to_vec(), width, height);
    };
    let out_w = ((width as f32 * scale).round() as usize).max(1);
    let out_h = ((height as f32 * scale).round() as usize).max(1);
    let mut out = vec![255u8; out_w * out_h];
    for y in 0..out_h {
        let sy = (y as f32 / scale).min((height - 1) as f32);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(height - 1);
        let fy = sy - y0 as f32;
        for x in 0..out_w {
            let sx = (x as f32 / scale).min((width - 1) as f32);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(width - 1);
            let fx = sx - x0 as f32;
            let v00 = gray[y0 * width + x0] as f32;
            let v10 = gray[y0 * width + x1] as f32;
            let v01 = gray[y1 * width + x0] as f32;
            let v11 = gray[y1 * width + x1] as f32;
            let top = v00 + (v10 - v00) * fx;
            let bot = v01 + (v11 - v01) * fx;
            out[y * out_w + x] = (top + (bot - top) * fy).round() as u8;
        }
    }
    (out, out_w, out_h)
}

fn encode_padded_pgm(gray: &[u8], width: usize, height: usize) -> (Vec<u8>, usize, usize) {
    let (pw, ph) = (width + PADDING_PX * 2, height + PADDING_PX * 2);
    let header = format!("P5\n{} {}\n255\n", pw, ph);
    let mut out = Vec::with_capacity(header.len() + pw * ph);
    out.extend_from_slice(header.as_bytes());
    let body_start = out.len();
    out.resize(body_start + pw * ph, 255u8);

    for y in 0..height {
        let dst = body_start + (y + PADDING_PX) * pw + PADDING_PX;
        out[dst..dst + width].copy_from_slice(&gray[y * width..(y + 1) * width]);
    }
    (out, pw, ph)
}

fn fnv1a_hash(data: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in data {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}
