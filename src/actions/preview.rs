const MAGIC: &[u8] = b"DDS ";
const HEADER_BYTES: usize = 128;
const DX10_HEADER_BYTES: usize = 20;
const HEIGHT_OFFSET: usize = 12;
const WIDTH_OFFSET: usize = 16;
const FOURCC_OFFSET: usize = 84;
const DXGI_OFFSET: usize = 128;
const BLOCK: usize = 4;
const BC1_BLOCK_BYTES: usize = 8;
const BC3_BLOCK_BYTES: usize = 16;
const BC3_COLOR_OFFSET: usize = 8;
const DXGI_BC1: [u32; 3] = [70, 71, 72];
const DXGI_BC3: [u32; 3] = [76, 77, 78];
const DXGI_DX10: &[u8] = b"DX10";
const HEADER_FLAGS: u32 = 0x0008_1007;
const PIXEL_FORMAT_BYTES: u32 = 32;
const PIXEL_FORMAT_FOURCC: u32 = 0x4;
const CAPS_TEXTURE: u32 = 0x1000;
const DXGI_BC1_UNORM_SRGB: u32 = 72;
const DIMENSION_TEXTURE2D: u32 = 3;
const INSET_SHIFT: i32 = 4;

pub const SIZE: usize = 1024;

#[derive(Clone, Copy)]
enum Format {
    Bc1,
    Bc3,
}

pub fn from_dds(bytes: &[u8]) -> Result<Vec<u8>, String> {
    if bytes.len() < HEADER_BYTES || !bytes.starts_with(MAGIC) {
        return Err("not a DDS image".to_string());
    }
    let height = read_u32(bytes, HEIGHT_OFFSET) as usize;
    let width = read_u32(bytes, WIDTH_OFFSET) as usize;
    let fourcc = &bytes[FOURCC_OFFSET..FOURCC_OFFSET + 4];
    let (format, data) = match fourcc {
        b"DXT1" => (Format::Bc1, HEADER_BYTES),
        b"DXT4" | b"DXT5" => (Format::Bc3, HEADER_BYTES),
        _ if fourcc == DXGI_DX10 && bytes.len() >= HEADER_BYTES + DX10_HEADER_BYTES => {
            let dxgi = read_u32(bytes, DXGI_OFFSET);
            let data = HEADER_BYTES + DX10_HEADER_BYTES;
            if DXGI_BC1.contains(&dxgi) {
                (Format::Bc1, data)
            } else if DXGI_BC3.contains(&dxgi) {
                (Format::Bc3, data)
            } else {
                return Err(format!("unsupported DXGI format {dxgi}"));
            }
        }
        _ => {
            return Err(format!(
                "unsupported format {}",
                String::from_utf8_lossy(fourcc)
            ));
        }
    };
    if width == 0 || height == 0 {
        return Err("empty image".to_string());
    }
    let rgb = decode(&bytes[data..], width, height, format)?;
    let scaled = resize(&rgb, width, height, SIZE, SIZE);
    Ok(encode(&scaled, SIZE, SIZE))
}

fn decode(data: &[u8], width: usize, height: usize, format: Format) -> Result<Vec<u8>, String> {
    let blocks_wide = width.div_ceil(BLOCK);
    let blocks_high = height.div_ceil(BLOCK);
    let (stride, color) = match format {
        Format::Bc1 => (BC1_BLOCK_BYTES, 0),
        Format::Bc3 => (BC3_BLOCK_BYTES, BC3_COLOR_OFFSET),
    };
    if data.len() < blocks_wide * blocks_high * stride {
        return Err("image data is truncated".to_string());
    }
    let mut rgb = vec![0u8; width * height * 3];
    for block_y in 0..blocks_high {
        for block_x in 0..blocks_wide {
            let start = (block_y * blocks_wide + block_x) * stride + color;
            let block = &data[start..start + BC1_BLOCK_BYTES];
            let c0 = u16::from_le_bytes([block[0], block[1]]);
            let c1 = u16::from_le_bytes([block[2], block[3]]);
            let palette = palette(c0, c1, matches!(format, Format::Bc1));
            let indices = read_u32(block, 4);
            for row in 0..BLOCK {
                let y = block_y * BLOCK + row;
                if y >= height {
                    break;
                }
                for column in 0..BLOCK {
                    let x = block_x * BLOCK + column;
                    if x >= width {
                        break;
                    }
                    let index = (indices >> (2 * (row * BLOCK + column))) & 3;
                    let pixel = (y * width + x) * 3;
                    rgb[pixel..pixel + 3].copy_from_slice(&palette[index as usize]);
                }
            }
        }
    }
    Ok(rgb)
}

fn palette(c0: u16, c1: u16, three_color: bool) -> [[u8; 3]; 4] {
    let a = expand(c0);
    let b = expand(c1);
    let mix = |weight_a: u16, weight_b: u16, total: u16| {
        let mut color = [0u8; 3];
        for channel in 0..3 {
            color[channel] =
                ((a[channel] as u16 * weight_a + b[channel] as u16 * weight_b) / total) as u8;
        }
        color
    };
    if c0 > c1 || !three_color {
        [a, b, mix(2, 1, 3), mix(1, 2, 3)]
    } else {
        [a, b, mix(1, 1, 2), [0, 0, 0]]
    }
}

fn expand(color: u16) -> [u8; 3] {
    let r = ((color >> 11) & 31) as u8;
    let g = ((color >> 5) & 63) as u8;
    let b = (color & 31) as u8;
    [
        (r << 3) | (r >> 2),
        (g << 2) | (g >> 4),
        (b << 3) | (b >> 2),
    ]
}

fn resize(rgb: &[u8], width: usize, height: usize, out_width: usize, out_height: usize) -> Vec<u8> {
    let columns = weights(width, out_width);
    let rows = weights(height, out_height);
    let mut horizontal = vec![0f32; out_width * height * 3];
    for y in 0..height {
        let source = &rgb[y * width * 3..(y + 1) * width * 3];
        let target = &mut horizontal[y * out_width * 3..(y + 1) * out_width * 3];
        for (x, taps) in columns.iter().enumerate() {
            let mut sum = [0f32; 3];
            for &(index, weight) in taps {
                for channel in 0..3 {
                    sum[channel] += source[index * 3 + channel] as f32 * weight;
                }
            }
            target[x * 3..x * 3 + 3].copy_from_slice(&sum);
        }
    }
    let mut out = vec![0u8; out_width * out_height * 3];
    for (y, taps) in rows.iter().enumerate() {
        let target = &mut out[y * out_width * 3..(y + 1) * out_width * 3];
        for (value, slot) in target.iter_mut().enumerate() {
            let mut sum = 0f32;
            for &(index, weight) in taps {
                sum += horizontal[index * out_width * 3 + value] * weight;
            }
            *slot = sum.round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}

fn weights(source: usize, target: usize) -> Vec<Vec<(usize, f32)>> {
    let scale = source as f32 / target as f32;
    let radius = scale.max(1.0);
    (0..target)
        .map(|index| {
            let center = (index as f32 + 0.5) * scale;
            let first = (center - radius).floor().max(0.0) as usize;
            let last = ((center + radius).ceil() as usize).min(source);
            let mut taps: Vec<(usize, f32)> = (first..last)
                .filter_map(|sample| {
                    let distance = ((sample as f32 + 0.5 - center) / radius).abs();
                    (distance < 1.0).then_some((sample, 1.0 - distance))
                })
                .collect();
            let total: f32 = taps.iter().map(|&(_, weight)| weight).sum();
            if total > 0.0 {
                taps.iter_mut().for_each(|tap| tap.1 /= total);
            } else {
                taps = vec![(((center as usize).min(source - 1)), 1.0)];
            }
            taps
        })
        .collect()
}

fn encode(rgb: &[u8], width: usize, height: usize) -> Vec<u8> {
    let blocks_wide = width / BLOCK;
    let blocks_high = height / BLOCK;
    let linear = blocks_wide * blocks_high * BC1_BLOCK_BYTES;
    let mut out = Vec::with_capacity(HEADER_BYTES + DX10_HEADER_BYTES + linear);
    out.extend_from_slice(&header(width, height, linear));
    for block_y in 0..blocks_high {
        for block_x in 0..blocks_wide {
            let mut pixels = [[0i32; 3]; 16];
            for row in 0..BLOCK {
                for column in 0..BLOCK {
                    let pixel = ((block_y * BLOCK + row) * width + block_x * BLOCK + column) * 3;
                    for channel in 0..3 {
                        pixels[row * BLOCK + column][channel] = rgb[pixel + channel] as i32;
                    }
                }
            }
            out.extend_from_slice(&encode_block(&pixels));
        }
    }
    out
}

fn encode_block(pixels: &[[i32; 3]; 16]) -> [u8; 8] {
    let mut low = [255i32; 3];
    let mut high = [0i32; 3];
    let mut mean = [0i32; 3];
    for pixel in pixels {
        for channel in 0..3 {
            low[channel] = low[channel].min(pixel[channel]);
            high[channel] = high[channel].max(pixel[channel]);
            mean[channel] += pixel[channel];
        }
    }
    mean.iter_mut().for_each(|value| *value /= 16);
    let mut covariance = [0i32; 3];
    for pixel in pixels {
        let r = pixel[0] - mean[0];
        let g = pixel[1] - mean[1];
        let b = pixel[2] - mean[2];
        covariance[0] += r * g;
        covariance[1] += r * b;
        covariance[2] += g * b;
    }
    let (mut start, mut end) = (low, high);
    if covariance[0] < 0 && covariance[1] < 0 {
        std::mem::swap(&mut start[0], &mut end[0]);
    } else if covariance[0] < 0 && covariance[2] < 0 {
        std::mem::swap(&mut start[1], &mut end[1]);
    } else if covariance[1] < 0 && covariance[2] < 0 {
        std::mem::swap(&mut start[2], &mut end[2]);
    }
    for channel in 0..3 {
        let inset = (end[channel] - start[channel]) >> INSET_SHIFT;
        start[channel] += inset;
        end[channel] -= inset;
    }
    let mut c0 = pack(end);
    let mut c1 = pack(start);
    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    let mut block = [0u8; 8];
    block[0..2].copy_from_slice(&c0.to_le_bytes());
    block[2..4].copy_from_slice(&c1.to_le_bytes());
    if c0 == c1 {
        return block;
    }
    let colors = palette(c0, c1, false);
    let mut indices = 0u32;
    for (position, pixel) in pixels.iter().enumerate() {
        let mut best = 0;
        let mut best_distance = i32::MAX;
        for (index, color) in colors.iter().enumerate() {
            let distance: i32 = (0..3)
                .map(|channel| {
                    let delta = pixel[channel] - color[channel] as i32;
                    delta * delta
                })
                .sum();
            if distance < best_distance {
                best_distance = distance;
                best = index;
            }
        }
        indices |= (best as u32) << (2 * position);
    }
    block[4..8].copy_from_slice(&indices.to_le_bytes());
    block
}

fn pack(color: [i32; 3]) -> u16 {
    let r = (color[0].clamp(0, 255) as u16 * 31 + 127) / 255;
    let g = (color[1].clamp(0, 255) as u16 * 63 + 127) / 255;
    let b = (color[2].clamp(0, 255) as u16 * 31 + 127) / 255;
    (r << 11) | (g << 5) | b
}

fn header(width: usize, height: usize, linear: usize) -> [u8; HEADER_BYTES + DX10_HEADER_BYTES] {
    let mut header = [0u8; HEADER_BYTES + DX10_HEADER_BYTES];
    let mut put = |offset: usize, value: u32| {
        header[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    };
    put(4, 124);
    put(8, HEADER_FLAGS);
    put(HEIGHT_OFFSET, height as u32);
    put(WIDTH_OFFSET, width as u32);
    put(20, linear as u32);
    put(28, 1);
    put(76, PIXEL_FORMAT_BYTES);
    put(80, PIXEL_FORMAT_FOURCC);
    put(108, CAPS_TEXTURE);
    put(DXGI_OFFSET, DXGI_BC1_UNORM_SRGB);
    put(DXGI_OFFSET + 4, DIMENSION_TEXTURE2D);
    put(DXGI_OFFSET + 12, 1);
    header[..4].copy_from_slice(MAGIC);
    header[FOURCC_OFFSET..FOURCC_OFFSET + 4].copy_from_slice(DXGI_DX10);
    header
}

fn read_u32(bytes: &[u8], offset: usize) -> u32 {
    let mut word = [0; 4];
    word.copy_from_slice(&bytes[offset..offset + 4]);
    u32::from_le_bytes(word)
}
