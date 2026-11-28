//! Local PNG/GIF cape decoder, state variant scanner, glow extractor, and 4 MiB dynamic texture LRU cache.

use super::builtin::{BUILTIN_CAPES, generate_builtin_cape};
use super::{CapeDefinition, CapeOrigin, CapeState};
use mod_api::{ClientHost, ConfigEntryKind, ConfigFiles, ConfigPath, Identifier};
use png::Transformations;
use std::collections::{BTreeMap, HashMap};
use std::io::Cursor;

/// Max side length per uploaded cape texture so multiple animated/player capes stay safely under Horizon's 4 MiB cap.
pub const MAX_CAPE_WIDTH: u32 = 512;
pub const MAX_CAPE_HEIGHT: u32 = 256;
pub const MAX_TEXTURE_BUDGET_BYTES: u64 = 3_200_000;

#[derive(Clone, Debug)]
pub struct DecodedImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct AnimatedFrames {
    pub width: u32,
    pub height: u32,
    pub frames: Vec<Vec<u8>>,
    pub delays_ms: Vec<u32>,
}

#[derive(Clone, Debug)]
pub enum CapePixels {
    Still(DecodedImage),
    Animated(AnimatedFrames),
}

impl CapePixels {
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::Still(img) => (img.width, img.height),
            Self::Animated(anim) => (anim.width, anim.height),
        }
    }

    pub fn frame_at(&self, time_ms: u64) -> (&[u8], u32, u32) {
        match self {
            Self::Still(img) => (&img.rgba, img.width, img.height),
            Self::Animated(anim) => {
                if anim.frames.is_empty() {
                    return (&[], anim.width, anim.height);
                }
                let total: u64 = anim.delays_ms.iter().map(|&d| u64::from(d.max(20))).sum();
                if total == 0 || anim.frames.len() == 1 {
                    return (&anim.frames[0], anim.width, anim.height);
                }
                let mut t = time_ms % total;
                for (i, &delay) in anim.delays_ms.iter().enumerate() {
                    let d = u64::from(delay.max(20));
                    if t < d {
                        return (&anim.frames[i], anim.width, anim.height);
                    }
                    t -= d;
                }
                (&anim.frames[0], anim.width, anim.height)
            }
        }
    }

    pub fn first_frame_index(&self, time_ms: u64) -> usize {
        match self {
            Self::Still(_) => 0,
            Self::Animated(anim) => {
                if anim.frames.len() <= 1 {
                    return 0;
                }
                let total: u64 = anim.delays_ms.iter().map(|&d| u64::from(d.max(20))).sum();
                if total == 0 {
                    return 0;
                }
                let mut t = time_ms % total;
                for (i, &delay) in anim.delays_ms.iter().enumerate() {
                    let d = u64::from(delay.max(20));
                    if t < d {
                        return i;
                    }
                    t -= d;
                }
                0
            }
        }
    }
}

/// Downscale nearest-neighbor so dimensions stay `<= max_w x max_h` while keeping aspect ratio.
pub fn downscale_rgba(width: u32, height: u32, rgba: Vec<u8>, max_w: u32, max_h: u32) -> DecodedImage {
    if width <= max_w && height <= max_h {
        return DecodedImage { width, height, rgba };
    }
    let scale = (max_w as f32 / width.max(1) as f32).min(max_h as f32 / height.max(1) as f32);
    let nw = ((width as f32 * scale).round() as u32).max(1);
    let nh = ((height as f32 * scale).round() as u32).max(1);
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        let sy = (y * height / nh).min(height - 1);
        for x in 0..nw {
            let sx = (x * width / nw).min(width - 1);
            let src = ((sy * width + sx) * 4) as usize;
            let dst = ((y * nw + x) * 4) as usize;
            if src + 4 <= rgba.len() {
                out[dst..dst + 4].copy_from_slice(&rgba[src..src + 4]);
            }
        }
    }
    DecodedImage { width: nw, height: nh, rgba: out }
}

/// Generates a 64x32 thumbnail from any cape frame to fit wardrobe grid with ~8 KiB cost.
pub fn make_thumbnail(rgba: &[u8], width: u32, height: u32) -> DecodedImage {
    downscale_rgba(width, height, rgba.to_vec(), 64, 32)
}

/// Extracts emissive glow mask pixels (`a > 127 && r + g + b > 384`, matching `CapeGlow.java`).
pub fn extract_glow_mask(width: u32, height: u32, rgba: &[u8]) -> Option<DecodedImage> {
    let mut out = vec![0u8; (width * height * 4) as usize];
    let mut any = false;
    for (dst, src) in out.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        let lum = u16::from(src[0]) + u16::from(src[1]) + u16::from(src[2]);
        if src[3] > 127 && lum > 384 {
            dst.copy_from_slice(src);
            any = true;
        }
    }
    any.then_some(DecodedImage { width, height, rgba: out })
}

pub fn accent_rgb_of(rgba: &[u8]) -> u32 {
    let mut r_sum = 0u64;
    let mut g_sum = 0u64;
    let mut b_sum = 0u64;
    let mut cnt = 0u64;
    for px in rgba.chunks_exact(4) {
        if px[3] > 50 {
            r_sum += u64::from(px[0]);
            g_sum += u64::from(px[1]);
            b_sum += u64::from(px[2]);
            cnt += 1;
        }
    }
    if cnt == 0 {
        return 0x7A90FF;
    }
    let r = (r_sum / cnt).min(255) as u32;
    let g = (g_sum / cnt).min(255) as u32;
    let b = (b_sum / cnt).min(255) as u32;
    (r << 16) | (g << 8) | b
}

pub fn decode_png(bytes: &[u8]) -> Result<DecodedImage, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::STRIP_16);
    let mut reader = decoder.read_info().map_err(|e| format!("png header: {e}"))?;
    let buf_len = reader.output_buffer_size();
    if buf_len > 32 * 1024 * 1024 {
        return Err("png exceeds 32 MiB raw pixel guard".to_owned());
    }
    let mut raw = vec![0u8; buf_len];
    let info = reader.next_frame(&mut raw).map_err(|e| format!("png decode: {e}"))?;
    raw.truncate(info.buffer_size());

    let rgba = match info.color_type {
        png::ColorType::Rgba => raw,
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for c in raw.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for c in raw.chunks_exact(2) {
                out.extend_from_slice(&[c[0], c[0], c[0], c[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for &g in &raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => return Err("unexpected indexed PNG after EXPAND".to_owned()),
    };
    Ok(downscale_rgba(info.width, info.height, rgba, MAX_CAPE_WIDTH, MAX_CAPE_HEIGHT))
}

pub fn decode_gif(bytes: &[u8]) -> Result<CapePixels, String> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = opts.read_info(Cursor::new(bytes)).map_err(|e| format!("gif header: {e}"))?;
    let cw = u32::from(decoder.width()).max(1);
    let ch = u32::from(decoder.height()).max(1);
    if cw.saturating_mul(ch) > 4096 * 4096 {
        return Err("gif dimensions exceed guard".to_owned());
    }

    let mut canvas = vec![0u8; (cw * ch * 4) as usize];
    let mut frames_out = Vec::new();
    let mut delays = Vec::new();
    let mut out_w = cw.min(MAX_CAPE_WIDTH);
    let mut out_h = ch.min(MAX_CAPE_HEIGHT);

    // Cap decoded byte footprint for animated GIFs.
    const MAX_FRAMES: usize = 60;
    while let Some(frame) = decoder.read_next_frame().map_err(|e| format!("gif frame: {e}"))? {
        let prev_canvas = if frame.dispose == gif::DisposalMethod::Previous {
            Some(canvas.clone())
        } else {
            None
        };

        let fw = u32::from(frame.width);
        let fh = u32::from(frame.height);
        let fx = u32::from(frame.left);
        let fy = u32::from(frame.top);

        for y in 0..fh {
            let cy = fy + y;
            if cy >= ch {
                continue;
            }
            for x in 0..fw {
                let cx = fx + x;
                if cx >= cw {
                    continue;
                }
                let src = ((y * fw + x) * 4) as usize;
                let dst = ((cy * cw + cx) * 4) as usize;
                if src + 4 <= frame.buffer.len() && dst + 4 <= canvas.len() {
                    let a = frame.buffer[src + 3];
                    if a > 0 {
                        canvas[dst..dst + 4].copy_from_slice(&frame.buffer[src..src + 4]);
                    }
                }
            }
        }

        let scaled = downscale_rgba(cw, ch, canvas.clone(), MAX_CAPE_WIDTH, MAX_CAPE_HEIGHT);
        out_w = scaled.width;
        out_h = scaled.height;
        frames_out.push(scaled.rgba);
        // GIF delay is in centiseconds (10ms units).
        delays.push((u32::from(frame.delay) * 10).max(40));

        match frame.dispose {
            gif::DisposalMethod::Background => {
                for y in 0..fh {
                    let cy = fy + y;
                    if cy >= ch {
                        continue;
                    }
                    for x in 0..fw {
                        let cx = fx + x;
                        if cx >= cw {
                            continue;
                        }
                        let dst = ((cy * cw + cx) * 4) as usize;
                        if dst + 4 <= canvas.len() {
                            canvas[dst..dst + 4].copy_from_slice(&[0, 0, 0, 0]);
                        }
                    }
                }
            }
            gif::DisposalMethod::Previous => {
                if let Some(prev) = prev_canvas {
                    canvas = prev;
                }
            }
            _ => {}
        }

        if frames_out.len() >= MAX_FRAMES {
            break;
        }
    }

    if frames_out.is_empty() {
        return Err("gif contains no frames".to_owned());
    }
    if frames_out.len() == 1 {
        return Ok(CapePixels::Still(DecodedImage {
            width: out_w,
            height: out_h,
            rgba: frames_out.into_iter().next().unwrap_or_default(),
        }));
    }
    Ok(CapePixels::Animated(AnimatedFrames {
        width: out_w,
        height: out_h,
        frames: frames_out,
        delays_ms: delays,
    }))
}

fn decode_image_auto(filename: &str, bytes: &[u8]) -> Result<CapePixels, String> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".gif") || bytes.starts_with(b"GIF8") {
        decode_gif(bytes)
    } else {
        decode_png(bytes).map(CapePixels::Still)
    }
}

fn sanitize_id(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        let lc = c.to_ascii_lowercase();
        if lc.is_ascii_lowercase() || lc.is_ascii_digit() || lc == '_' || lc == '-' {
            out.push(lc);
        } else if lc == ' ' || lc == '.' {
            out.push('_');
        }
    }
    if out.is_empty() {
        "custom_cape".to_owned()
    } else {
        out
    }
}

fn prettify_name(id: &str) -> String {
    id.split(['_', '-'])
        .filter(|s| !s.is_empty())
        .map(|w| {
            let mut ch = w.chars();
            match ch.next() {
                Some(first) => format!("{}{}", first.to_ascii_uppercase(), ch.as_str()),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Scans `capes/` inside `host.data_files()` and combines with clean-room built-in capes.
pub fn scan_capes(files: &dyn ConfigFiles) -> BTreeMap<String, CapeDefinition> {
    let mut map = BTreeMap::new();

    for b in BUILTIN_CAPES {
        let (rgba, glow_rgba) = generate_builtin_cape(b.id);
        let main = CapePixels::Still(DecodedImage {
            width: 64,
            height: 32,
            rgba,
        });
        let glow = Some(DecodedImage {
            width: 64,
            height: 32,
            rgba: glow_rgba,
        });
        map.insert(
            b.id.to_owned(),
            CapeDefinition {
                id: b.id.to_owned(),
                name: b.name.to_owned(),
                origin: CapeOrigin::Builtin,
                accent_rgb: b.accent_rgb,
                main,
                glow,
                states: [None, None, None, None, None],
            },
        );
    }

    let Ok(folder) = ConfigPath::new("capes") else {
        return map;
    };
    let mut entries = Vec::new();
    let mut after: Option<String> = None;
    loop {
        match files.list(&folder, after.as_deref(), 256) {
            Ok(page) if !page.is_empty() => {
                after = page.last().map(|e| e.name.clone());
                for entry in page {
                    if entry.stat.kind == ConfigEntryKind::File {
                        entries.push(entry.name);
                    }
                }
                if entries.len() >= 512 {
                    break;
                }
            }
            _ => break,
        }
    }

    // Group main files and companion `_sneak`, `_sprint`, `_glide`, `_swim`, `_hurt`, `_glow` files.
    let mut raw_decoded: HashMap<String, (String, CapePixels)> = HashMap::new();
    for name in entries {
        let lower = name.to_ascii_lowercase();
        if !(lower.ends_with(".png") || lower.ends_with(".gif")) {
            continue;
        }
        let stem = &name[..name.len() - 4];
        let key = sanitize_id(stem);
        let Ok(path) = ConfigPath::new(&format!("capes/{name}")) else {
            continue;
        };
        if let Ok(bytes) = files.read(&path) {
            if let Ok(pixels) = decode_image_auto(&name, &bytes) {
                raw_decoded.insert(key, (name, pixels));
            }
        }
    }

    let suffixes: [(&str, Option<CapeState>); 6] = [
        ("_glow", None),
        ("_sneak", Some(CapeState::Sneak)),
        ("_sprint", Some(CapeState::Sprint)),
        ("_glide", Some(CapeState::Glide)),
        ("_swim", Some(CapeState::Swim)),
        ("_hurt", Some(CapeState::Hurt)),
    ];

    let keys: Vec<String> = raw_decoded.keys().cloned().collect();
    for key in keys {
        // Skip companion files when building top-level cape entries.
        if suffixes.iter().any(|(suf, _)| key.ends_with(suf)) {
            continue;
        }
        let Some((_orig_name, main)) = raw_decoded.get(&key).cloned() else {
            continue;
        };

        let mut glow = raw_decoded.get(&format!("{key}_glow")).map(|(_, px)| {
            let (bytes, w, h) = px.frame_at(0);
            DecodedImage {
                width: w,
                height: h,
                rgba: bytes.to_vec(),
            }
        });
        let (first_rgba, fw, fh) = main.frame_at(0);
        let accent_rgb = accent_rgb_of(first_rgba);
        if glow.is_none() {
            glow = extract_glow_mask(fw, fh, first_rgba);
        }

        let mut states: [Option<CapePixels>; 5] = [None, None, None, None, None];
        for (suf, st) in &suffixes {
            if let Some(state) = st {
                if let Some((_, px)) = raw_decoded.get(&format!("{key}{suf}")) {
                    states[state.index()] = Some(px.clone());
                }
            }
        }

        map.insert(
            key.clone(),
            CapeDefinition {
                id: key.clone(),
                name: prettify_name(&key),
                origin: CapeOrigin::LocalFile,
                accent_rgb,
                main,
                glow,
                states,
            },
        );
    }

    map
}

#[derive(Clone, Debug)]
struct UploadedSlot {
    id: Identifier,
    sprite_name: String,
    width: u32,
    height: u32,
    bytes: u64,
    last_used_tick: u64,
    last_frame_idx: usize,
    cape_key: String,
}

/// Manages Horizon dynamic textures (`<= 4 MiB` total per mod) with LRU eviction.
#[derive(Debug, Default)]
pub struct DynamicCapeTextures {
    slots: HashMap<String, UploadedSlot>,
    total_bytes: u64,
}

impl DynamicCapeTextures {
    pub fn sprite_for(&self, slot_key: &str) -> Option<&str> {
        self.slots.get(slot_key).map(|s| s.sprite_name.as_str())
    }

    pub fn ensure_still(
        &mut self,
        host: &mut dyn ClientHost,
        slot_key: &str,
        path_suffix: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
        tick: u64,
        cape_key: &str,
    ) -> Option<String> {
        self.ensure_frame(host, slot_key, path_suffix, width, height, rgba, 0, tick, cape_key)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ensure_frame(
        &mut self,
        host: &mut dyn ClientHost,
        slot_key: &str,
        path_suffix: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
        frame_idx: usize,
        tick: u64,
        cape_key: &str,
    ) -> Option<String> {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return None;
        }
        let needed_bytes = u64::from(width) * u64::from(height) * 4;

        if let Some(existing) = self.slots.get_mut(slot_key) {
            existing.last_used_tick = tick;
            if existing.cape_key == cape_key
                && existing.width == width
                && existing.height == height
                && existing.last_frame_idx == frame_idx
            {
                return Some(existing.sprite_name.clone());
            }
            if existing.width == width && existing.height == height {
                let id = existing.id.clone();
                if host.update_dynamic_texture(&id, width, height, rgba).is_ok() {
                    existing.cape_key = cape_key.to_owned();
                    existing.last_frame_idx = frame_idx;
                    return Some(existing.sprite_name.clone());
                }
            }
            // Recreate if dimensions changed.
            let old = self.slots.remove(slot_key)?;
            let _ = host.free_dynamic_texture(&old.id);
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }

        // Evict oldest unused slots if approaching Horizon's 4 MiB mod budget.
        let need_evict = |host: &dyn ClientHost, self_used: u64| -> bool {
            match host.dynamic_texture_budget() {
                Ok(b) => b.images == 0 || b.bytes < needed_bytes,
                Err(_) => self_used.saturating_add(needed_bytes) > MAX_TEXTURE_BUDGET_BYTES,
            }
        };
        if need_evict(host, self.total_bytes) {
            let mut candidates: Vec<(String, u64)> = self
                .slots
                .iter()
                .filter(|(k, _)| *k != slot_key && !k.starts_with("active"))
                .map(|(k, v)| (k.clone(), v.last_used_tick))
                .collect();
            candidates.sort_by_key(|(_, t)| *t);
            for (evict_key, _) in candidates {
                if !need_evict(host, self.total_bytes) {
                    break;
                }
                if let Some(removed) = self.slots.remove(&evict_key) {
                    let _ = host.free_dynamic_texture(&removed.id);
                    self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
                }
            }
        }

        let clean_path = format!("cape/{}", sanitize_id(path_suffix));
        let id = Identifier::from_parts(crate::config::MOD_ID, &clean_path).ok()?;
        let sprite_name = id.to_string();
        if host.create_dynamic_texture(&id, width, height, rgba).is_ok() {
            self.total_bytes = self.total_bytes.saturating_add(needed_bytes);
            self.slots.insert(
                slot_key.to_owned(),
                UploadedSlot {
                    id,
                    sprite_name: sprite_name.clone(),
                    width,
                    height,
                    bytes: needed_bytes,
                    last_used_tick: tick,
                    last_frame_idx: frame_idx,
                    cape_key: cape_key.to_owned(),
                },
            );
            Some(sprite_name)
        } else {
            None
        }
    }

    pub fn free_all(&mut self, host: &mut dyn ClientHost) {
        for (_, slot) in self.slots.drain() {
            let _ = host.free_dynamic_texture(&slot.id);
        }
        self.total_bytes = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downscale_respects_bounds() {
        let big = vec![255u8; 1024 * 512 * 4];
        let scaled = downscale_rgba(1024, 512, big, MAX_CAPE_WIDTH, MAX_CAPE_HEIGHT);
        assert!(scaled.width <= MAX_CAPE_WIDTH);
        assert!(scaled.height <= MAX_CAPE_HEIGHT);
        assert_eq!(scaled.rgba.len(), (scaled.width * scaled.height * 4) as usize);
    }

    #[test]
    fn glow_mask_threshold_matches_reference() {
        // Bright pixel (200+200+200 = 600 > 384, alpha 255 > 127) & dark pixel (20,20,20)
        let img = vec![
            200, 200, 200, 255,
            20, 20, 20, 255,
        ];
        let mask = extract_glow_mask(2, 1, &img).expect("should find bright pixel");
        assert_eq!(&mask.rgba[0..4], &[200, 200, 200, 255]);
        assert_eq!(&mask.rgba[4..8], &[0, 0, 0, 0]);
    }
}
