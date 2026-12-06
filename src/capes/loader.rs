//! Local PNG/GIF cape decoder, state variant scanner, built-in runtime sprites, and `mod_image` composite atlas.

use super::builtin::{BUILTIN_CAPES, generate_builtin_cape};
use super::{CapeDefinition, CapeOrigin, CapeState};
use mod_api::{ClientHost, ConfigEntryKind, ConfigFiles, ConfigPath, Identifier, RuntimeSprite, TextureAtlas};
use png::Transformations;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::Cursor;

/// Max side length per decoded/uploaded local cape texture so it fits cleanly inside the composite `mod_image` quadrant.
pub const MAX_CAPE_WIDTH: u32 = 256;
pub const MAX_CAPE_HEIGHT: u32 = 128;
pub const MAX_CAPE_FILE_BYTES: u64 = 8 * 1024 * 1024;
pub const MAX_GIF_PIXELS: u32 = 1024 * 1024;
pub const MAX_GIF_FRAMES: usize = 48;

/// Horizon's built-in dynamic atlas slot (`1024x1024`) patched via `ClientHost::mod_image`.
pub const MOD_IMAGE_SPRITE: &str = "horizon/modimage";
pub const MOD_IMAGE_SIZE: u32 = 1024;
/// Composite canvas size uploaded to `MOD_IMAGE_SPRITE` (top row: 256x128 active + 256x128 glow; bottom: 16x 64x32 slots).
pub const MOD_CANVAS_W: u32 = 512;
pub const MOD_CANVAS_H: u32 = 256;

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

/// Downscales nearest-neighbor from a slice so dimensions stay `<= max_w x max_h` without cloning oversized sources.
pub fn downscale_rgba_slice(
    width: u32,
    height: u32,
    rgba: &[u8],
    max_w: u32,
    max_h: u32,
) -> DecodedImage {
    if width <= max_w && height <= max_h {
        return DecodedImage {
            width,
            height,
            rgba: rgba.to_vec(),
        };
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

/// Downscale nearest-neighbor so dimensions stay `<= max_w x max_h` while keeping aspect ratio.
pub fn downscale_rgba(width: u32, height: u32, rgba: Vec<u8>, max_w: u32, max_h: u32) -> DecodedImage {
    if width <= max_w && height <= max_h {
        return DecodedImage { width, height, rgba };
    }
    downscale_rgba_slice(width, height, &rgba, max_w, max_h)
}

/// Encodes an RGBA8 image into fast PNG bytes for `RuntimeSprite`.
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
        return None;
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.set_filter(png::FilterType::NoFilter);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(rgba).ok()?;
    drop(writer);
    Some(out)
}

pub fn builtin_sprite_name(id: &str) -> String {
    format!("{}:gui/cape_{id}", crate::config::MOD_ID)
}

pub fn builtin_glow_sprite_name(id: &str) -> String {
    format!("{}:gui/cape_{id}_glow", crate::config::MOD_ID)
}

/// Builds static GUI-atlas `RuntimeSprite` entries for all clean-room built-in capes and glow masks.
pub fn builtin_runtime_sprites() -> Vec<RuntimeSprite> {
    let mut sprites = Vec::with_capacity(BUILTIN_CAPES.len() * 2);
    for b in BUILTIN_CAPES {
        let (rgba, glow_rgba) = generate_builtin_cape(b.id);
        if let (Ok(id), Some(png)) = (
            Identifier::parse(&builtin_sprite_name(b.id)),
            encode_png_rgba(64, 32, &rgba),
        ) {
            sprites.push(RuntimeSprite {
                atlas: TextureAtlas::Gui,
                id,
                png,
            });
        }
        if let (Ok(id), Some(png)) = (
            Identifier::parse(&builtin_glow_sprite_name(b.id)),
            encode_png_rgba(64, 32, &glow_rgba),
        ) {
            sprites.push(RuntimeSprite {
                atlas: TextureAtlas::Gui,
                id,
                png,
            });
        }
    }
    sprites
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

pub fn decode_gif_budgeted(
    bytes: &[u8],
    deadline_ms: Option<u64>,
    now_ms: impl Fn() -> u64,
) -> Result<CapePixels, String> {
    let mut opts = gif::DecodeOptions::new();
    opts.set_color_output(gif::ColorOutput::RGBA);
    let mut decoder = opts.read_info(Cursor::new(bytes)).map_err(|e| format!("gif header: {e}"))?;
    let cw = u32::from(decoder.width()).max(1);
    let ch = u32::from(decoder.height()).max(1);
    if cw.saturating_mul(ch) > MAX_GIF_PIXELS {
        return Err("gif dimensions exceed guard".to_owned());
    }

    let mut canvas = vec![0u8; (cw * ch * 4) as usize];
    let mut frames_out = Vec::new();
    let mut delays = Vec::new();
    let mut out_w = cw.min(MAX_CAPE_WIDTH);
    let mut out_h = ch.min(MAX_CAPE_HEIGHT);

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

        let scaled = downscale_rgba_slice(cw, ch, &canvas, MAX_CAPE_WIDTH, MAX_CAPE_HEIGHT);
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

        if frames_out.len() >= MAX_GIF_FRAMES {
            break;
        }
        if let Some(dl) = deadline_ms {
            if !frames_out.is_empty() && now_ms() >= dl {
                break;
            }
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

#[cfg(test)]
pub fn decode_gif(bytes: &[u8]) -> Result<CapePixels, String> {
    decode_gif_budgeted(bytes, None, || 0)
}

fn decode_image_auto_budgeted(
    filename: &str,
    bytes: &[u8],
    deadline_ms: Option<u64>,
    now_ms: impl Fn() -> u64,
) -> Result<CapePixels, String> {
    let lower = filename.to_ascii_lowercase();
    if lower.ends_with(".gif") || bytes.starts_with(b"GIF8") {
        decode_gif_budgeted(bytes, deadline_ms, now_ms)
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

const COMPANION_SUFFIXES: [(&str, Option<CapeState>); 6] = [
    ("_glow", None),
    ("_sneak", Some(CapeState::Sneak)),
    ("_sprint", Some(CapeState::Sprint)),
    ("_glide", Some(CapeState::Glide)),
    ("_swim", Some(CapeState::Swim)),
    ("_hurt", Some(CapeState::Hurt)),
];

fn split_companion_suffix(key: &str) -> Option<(&str, &'static str, Option<CapeState>)> {
    for &(suf, st) in &COMPANION_SUFFIXES {
        if let Some(base) = key.strip_suffix(suf) {
            if !base.is_empty() {
                return Some((base, suf, st));
            }
        }
    }
    None
}

fn should_accept_cape_entry(name: &str, kind: ConfigEntryKind, len: u64) -> bool {
    if kind != ConfigEntryKind::File || len > MAX_CAPE_FILE_BYTES {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".png") || lower.ends_with(".gif")
}

fn order_scan_queue(collected: Vec<String>, priority_ids: &[String]) -> VecDeque<String> {
    let mut prio_main = Vec::new();
    let mut prio_comp = Vec::new();
    let mut other_main = Vec::new();
    let mut other_comp = Vec::new();

    for name in collected {
        let Some(stem) = name.get(..name.len().saturating_sub(4)) else {
            continue;
        };
        let key = sanitize_id(stem);
        let (base, is_comp) = split_companion_suffix(&key).map_or((key.as_str(), false), |(b, _, _)| (b, true));
        let is_prio = priority_ids.iter().any(|p| p == base);
        match (is_prio, is_comp) {
            (true, false) => prio_main.push(name),
            (true, true) => prio_comp.push(name),
            (false, false) => other_main.push(name),
            (false, true) => other_comp.push(name),
        }
    }

    let mut queue = VecDeque::with_capacity(
        prio_main.len() + prio_comp.len() + other_main.len() + other_comp.len(),
    );
    queue.extend(prio_main);
    queue.extend(prio_comp);
    queue.extend(other_main);
    queue.extend(other_comp);
    queue
}

fn attach_companion_pixels(def: &mut CapeDefinition, state: Option<CapeState>, pixels: CapePixels) {
    if let Some(st) = state {
        def.states[st.index()] = Some(pixels);
    } else {
        let (rgba, w, h) = pixels.frame_at(0);
        def.glow = Some(DecodedImage {
            width: w,
            height: h,
            rgba: rgba.to_vec(),
        });
    }
}

/// Builds the map of clean-room built-in capes.
pub fn builtin_capes_map() -> BTreeMap<String, CapeDefinition> {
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
    map
}

#[derive(Debug, Default)]
enum ScanPhase {
    #[default]
    Idle,
    Listing {
        after: Option<String>,
        pages: u8,
        collected: Vec<String>,
        priority: Vec<String>,
    },
    Decoding {
        queue: VecDeque<String>,
        pending_companions: HashMap<String, HashMap<&'static str, CapePixels>>,
    },
}

/// Incremental tick-budgeted scanner for `capes/` inside `host.data_files()`.
#[derive(Debug, Default)]
pub struct CapeScanJob {
    phase: ScanPhase,
}

impl CapeScanJob {
    pub fn is_active(&self) -> bool {
        !matches!(self.phase, ScanPhase::Idle)
    }

    pub fn start(&mut self, priority_ids: Vec<String>) {
        self.phase = ScanPhase::Listing {
            after: None,
            pages: 0,
            collected: Vec::new(),
            priority: priority_ids,
        };
    }

    fn ingest_file_bytes(
        name: &str,
        bytes: &[u8],
        capes: &mut BTreeMap<String, CapeDefinition>,
        pending_companions: &mut HashMap<String, HashMap<&'static str, CapePixels>>,
        deadline_ms: Option<u64>,
        now_ms: impl Fn() -> u64,
    ) {
        if bytes.len() as u64 > MAX_CAPE_FILE_BYTES {
            return;
        }
        let Some(stem) = name.get(..name.len().saturating_sub(4)) else {
            return;
        };
        let key = sanitize_id(stem);
        let Ok(pixels) = decode_image_auto_budgeted(name, bytes, deadline_ms, now_ms) else {
            return;
        };

        if let Some((base_id, suf, st)) = split_companion_suffix(&key) {
            if let Some(def) = capes.get_mut(base_id).filter(|d| d.origin == CapeOrigin::LocalFile) {
                attach_companion_pixels(def, st, pixels);
            } else {
                pending_companions
                    .entry(base_id.to_owned())
                    .or_default()
                    .insert(suf, pixels);
            }
            return;
        }

        let mut waiting = pending_companions.remove(&key).unwrap_or_default();
        let mut glow = waiting.remove("_glow").map(|px| {
            let (rgba, w, h) = px.frame_at(0);
            DecodedImage {
                width: w,
                height: h,
                rgba: rgba.to_vec(),
            }
        });
        let (first_rgba, fw, fh) = pixels.frame_at(0);
        let accent_rgb = accent_rgb_of(first_rgba);
        if glow.is_none() {
            glow = extract_glow_mask(fw, fh, first_rgba);
        }
        let mut states: [Option<CapePixels>; 5] = [None, None, None, None, None];
        for (suf, st) in &COMPANION_SUFFIXES {
            if let Some(state) = st {
                if let Some(px) = waiting.remove(*suf) {
                    states[state.index()] = Some(px);
                }
            }
        }
        capes.insert(
            key.clone(),
            CapeDefinition {
                id: key.clone(),
                name: prettify_name(&key),
                origin: CapeOrigin::LocalFile,
                accent_rgb,
                main: pixels,
                glow,
                states,
            },
        );
    }

    /// Runs at most one directory page or one file decode per tick. Returns `true` when complete.
    pub fn step(
        &mut self,
        files: &dyn ConfigFiles,
        capes: &mut BTreeMap<String, CapeDefinition>,
        now_ms: impl Fn() -> u64,
        budget_ms: u64,
    ) -> bool {
        match &mut self.phase {
            ScanPhase::Idle => true,
            ScanPhase::Listing {
                after,
                pages,
                collected,
                priority,
            } => {
                let Ok(folder) = ConfigPath::new("capes") else {
                    self.phase = ScanPhase::Idle;
                    return true;
                };
                let mut listing_done = false;
                match files.list(&folder, after.as_deref(), 256) {
                    Ok(page) if !page.is_empty() => {
                        let page_len = page.len();
                        let next_after = page.last().map(|e| e.name.clone());
                        for entry in page {
                            if should_accept_cape_entry(&entry.name, entry.stat.kind, entry.stat.len) {
                                collected.push(entry.name);
                            }
                        }
                        *pages = pages.saturating_add(1);
                        let cursor_stalled = next_after.as_deref() == after.as_deref();
                        *after = next_after;
                        if page_len < 256 || cursor_stalled || *pages >= 2 || collected.len() >= 512 {
                            listing_done = true;
                        }
                    }
                    _ => {
                        listing_done = true;
                    }
                }
                if !listing_done {
                    return false;
                }
                let taken = std::mem::take(collected);
                let prio = std::mem::take(priority);
                let queue = order_scan_queue(taken, &prio);
                if queue.is_empty() {
                    self.phase = ScanPhase::Idle;
                    true
                } else {
                    self.phase = ScanPhase::Decoding {
                        queue,
                        pending_companions: HashMap::new(),
                    };
                    false
                }
            }
            ScanPhase::Decoding {
                queue,
                pending_companions,
            } => {
                if let Some(name) = queue.pop_front() {
                    if let Ok(path) = ConfigPath::new(&format!("capes/{name}")) {
                        if let Ok(bytes) = files.read(&path) {
                            let deadline = now_ms().saturating_add(budget_ms);
                            Self::ingest_file_bytes(
                                &name,
                                &bytes,
                                capes,
                                pending_companions,
                                Some(deadline),
                                &now_ms,
                            );
                        }
                    }
                }
                if queue.is_empty() {
                    self.phase = ScanPhase::Idle;
                    true
                } else {
                    false
                }
            }
        }
    }
}

/// Maps a cape's standard 0..16 UVs and 2D GUI rects onto either a standalone runtime sprite or a region of `horizon/modimage`.
#[derive(Clone, Debug, PartialEq)]
pub struct CapeTextureBinding {
    pub sprite: String,
    /// `[u_off, v_off, u_span, v_span]` in 0..16 `BlockEntityDrawContext::quad` units.
    pub uv_region: [f32; 4],
    /// `[px_x, px_y, px_w, px_h]` inside `sprite` for `DrawContext::sprite`.
    pub px_rect: [f32; 4],
}

impl CapeTextureBinding {
    pub fn full(sprite: impl Into<String>, w: u32, h: u32) -> Self {
        Self {
            sprite: sprite.into(),
            uv_region: [0.0, 0.0, 16.0, 16.0],
            px_rect: [0.0, 0.0, w as f32, h as f32],
        }
    }

    pub fn mod_image_region(ox: u32, oy: u32, w: u32, h: u32) -> Self {
        // `horizon/modimage` occupies a full 1024x1024 slot in `gui.atlas.sprites`, so BlockEntityDrawContext::quad
        // maps 0..16 across 1024x1024 even when a smaller canvas prefix is patched via `host.mod_image`.
        let inv = 16.0 / (MOD_IMAGE_SIZE as f32);
        Self {
            sprite: MOD_IMAGE_SPRITE.to_owned(),
            uv_region: [
                (ox as f32) * inv,
                (oy as f32) * inv,
                (w as f32) * inv,
                (h as f32) * inv,
            ],
            px_rect: [ox as f32, oy as f32, w as f32, h as f32],
        }
    }

    /// Maps standard `[u0, v0, u1, v1]` in 0..16 sprite units onto this binding's sub-region.
    #[inline]
    pub fn map_uv(&self, cape_uv: [f32; 4]) -> [f32; 4] {
        let [u_off, v_off, u_span, v_span] = self.uv_region;
        [
            u_off + (cape_uv[0] / 16.0) * u_span,
            v_off + (cape_uv[1] / 16.0) * v_span,
            u_off + (cape_uv[2] / 16.0) * u_span,
            v_off + (cape_uv[3] / 16.0) * v_span,
        ]
    }

    /// Front cape panel `(x=1..11, y=1..17 on a 64x32 sheet)` in sprite pixels for 2D `DrawContext::sprite`.
    pub fn front_face_px_rect(&self) -> [f32; 4] {
        let [px, py, pw, ph] = self.px_rect;
        [
            px + 1.0 * (pw / 64.0),
            py + 1.0 * (ph / 32.0),
            10.0 * (pw / 64.0),
            16.0 * (ph / 32.0),
        ]
    }
}

/// Manages hybrid cape textures: static built-in `RuntimeSprite`s + composite `MOD_IMAGE_SPRITE` regions for local PNG/GIFs.
#[derive(Debug, Default)]
pub struct DynamicCapeTextures {
    canvas: Vec<u8>,
    dirty: bool,
    bindings: HashMap<String, (String, CapeTextureBinding)>,
    player_slots: HashMap<String, usize>,
}

impl DynamicCapeTextures {
    pub fn binding_for(&self, slot_key: &str) -> Option<&CapeTextureBinding> {
        self.bindings.get(slot_key).map(|(_, b)| b)
    }

    pub fn bind_static(&mut self, slot_key: &str, cache_tag: &str, sprite: String, w: u32, h: u32) {
        if self.bindings.get(slot_key).is_some_and(|(tag, _)| tag == cache_tag) {
            return;
        }
        let binding = CapeTextureBinding::full(sprite, w, h);
        self.bindings.insert(slot_key.to_owned(), (cache_tag.to_owned(), binding));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bind_dynamic_region(
        &mut self,
        slot_key: &str,
        cache_tag: &str,
        ox: u32,
        oy: u32,
        max_w: u32,
        max_h: u32,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        if width == 0 || height == 0 || rgba.len() != (width * height * 4) as usize {
            return;
        }
        if self.bindings.get(slot_key).is_some_and(|(tag, _)| tag == cache_tag) {
            return;
        }
        if ox + max_w > MOD_CANVAS_W || oy + max_h > MOD_CANVAS_H {
            return;
        }

        if self.canvas.is_empty() {
            self.canvas = vec![0u8; (MOD_CANVAS_W * MOD_CANVAS_H * 4) as usize];
        }

        // Clear target region before blitting potentially smaller frame.
        for y in 0..max_h {
            let row_start = (((oy + y) * MOD_CANVAS_W + ox) * 4) as usize;
            let row_end = row_start + (max_w * 4) as usize;
            self.canvas[row_start..row_end].fill(0);
        }

        let (blit_rgba, bw, bh): (std::borrow::Cow<'_, [u8]>, u32, u32) =
            if width <= max_w && height <= max_h {
                (std::borrow::Cow::Borrowed(rgba), width, height)
            } else {
                let scaled = downscale_rgba_slice(width, height, rgba, max_w, max_h);
                (std::borrow::Cow::Owned(scaled.rgba), scaled.width, scaled.height)
            };

        let copy_w = bw.min(max_w);
        let copy_h = bh.min(max_h);
        for y in 0..copy_h {
            let src_start = (y * bw * 4) as usize;
            let src_end = src_start + (copy_w * 4) as usize;
            let dst_start = (((oy + y) * MOD_CANVAS_W + ox) * 4) as usize;
            self.canvas[dst_start..dst_start + (copy_w * 4) as usize]
                .copy_from_slice(&blit_rgba[src_start..src_end]);
        }

        self.dirty = true;
        let binding = CapeTextureBinding::mod_image_region(ox, oy, copy_w, copy_h);
        self.bindings.insert(slot_key.to_owned(), (cache_tag.to_owned(), binding));
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bind_dynamic_player_slot(
        &mut self,
        player_lc: &str,
        cache_tag: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) {
        let next_idx = self.player_slots.len();
        let slot_idx = if let Some(&idx) = self.player_slots.get(player_lc) {
            idx
        } else if next_idx < 16 {
            self.player_slots.insert(player_lc.to_owned(), next_idx);
            next_idx
        } else {
            return;
        };
        let ox = ((slot_idx % 8) as u32) * 64;
        let oy = 128 + ((slot_idx / 8) as u32) * 32;
        self.bind_dynamic_region(
            &format!("player_{player_lc}"),
            cache_tag,
            ox,
            oy,
            64,
            32,
            width,
            height,
            rgba,
        );
    }

    pub fn clear_slot(&mut self, slot_key: &str) {
        self.bindings.remove(slot_key);
    }

    pub fn packed_upload_region(&self) -> Option<(u32, u32, Vec<u8>)> {
        if self.canvas.is_empty() {
            return None;
        }
        let mut upload_w = 0u32;
        let mut upload_h = 0u32;
        for (_, binding) in self.bindings.values() {
            if binding.sprite == MOD_IMAGE_SPRITE {
                let x_end = (binding.px_rect[0] + binding.px_rect[2]).ceil().max(0.0) as u32;
                let y_end = (binding.px_rect[1] + binding.px_rect[3]).ceil().max(0.0) as u32;
                upload_w = upload_w.max(x_end);
                upload_h = upload_h.max(y_end);
            }
        }
        upload_w = upload_w.min(MOD_CANVAS_W);
        upload_h = upload_h.min(MOD_CANVAS_H);
        if upload_w == 0 || upload_h == 0 {
            return None;
        }
        let row_bytes = (upload_w * 4) as usize;
        let mut packed = Vec::with_capacity(row_bytes * upload_h as usize);
        for y in 0..upload_h {
            let start = (y * MOD_CANVAS_W * 4) as usize;
            packed.extend_from_slice(&self.canvas[start..start + row_bytes]);
        }
        Some((upload_w, upload_h, packed))
    }

    pub fn flush(&mut self, host: &mut dyn ClientHost) {
        if !self.dirty {
            return;
        }
        let Some((w, h, packed)) = self.packed_upload_region() else {
            self.dirty = false;
            return;
        };
        if host.mod_image(w, h, &packed) {
            self.dirty = false;
        }
    }

    pub fn reset(&mut self) {
        self.bindings.clear();
        self.player_slots.clear();
        if !self.canvas.is_empty() {
            self.canvas.fill(0);
        }
        self.dirty = false;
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
        let img = vec![
            200, 200, 200, 255,
            20, 20, 20, 255,
        ];
        let mask = extract_glow_mask(2, 1, &img).expect("should find bright pixel");
        assert_eq!(&mask.rgba[0..4], &[200, 200, 200, 255]);
        assert_eq!(&mask.rgba[4..8], &[0, 0, 0, 0]);
    }

    #[test]
    fn png_encode_round_trips_through_decoder() {
        let (rgba, _) = generate_builtin_cape("royal");
        let encoded = encode_png_rgba(64, 32, &rgba).expect("encode png");
        let decoded = decode_png(&encoded).expect("decode png");
        assert_eq!((decoded.width, decoded.height), (64, 32));
        assert_eq!(decoded.rgba, rgba);
    }

    #[test]
    fn texture_binding_maps_uv_for_full_and_subregion() {
        let full = CapeTextureBinding::full("custom_capes_hzn:gui/cape_royal", 64, 32);
        assert_eq!(full.map_uv([2.0, 4.0, 10.0, 12.0]), [2.0, 4.0, 10.0, 12.0]);

        let sub = CapeTextureBinding::mod_image_region(256, 128, 128, 64);
        let mapped = sub.map_uv([0.0, 0.0, 16.0, 16.0]);
        assert!((mapped[0] - 4.0).abs() < 1e-5);
        assert!((mapped[1] - 2.0).abs() < 1e-5);
        assert!((mapped[2] - 6.0).abs() < 1e-5);
        assert!((mapped[3] - 3.0).abs() < 1e-5);
    }

    #[test]
    fn entry_filter_checks_kind_ext_and_size() {
        assert!(should_accept_cape_entry("Test.PNG", ConfigEntryKind::File, 1024));
        assert!(should_accept_cape_entry("anim.gif", ConfigEntryKind::File, MAX_CAPE_FILE_BYTES));
        assert!(!should_accept_cape_entry("huge.png", ConfigEntryKind::File, MAX_CAPE_FILE_BYTES + 1));
        assert!(!should_accept_cape_entry("dir.png", ConfigEntryKind::Folder, 0));
        assert!(!should_accept_cape_entry("notes.txt", ConfigEntryKind::File, 16));
    }

    #[test]
    fn scan_prioritizes_equipped_and_attaches_companions_in_any_order() {
        let queue = order_scan_queue(
            vec![
                "alpha_sneak.png".to_owned(),
                "alpha.png".to_owned(),
                "hero_glide.png".to_owned(),
                "hero.png".to_owned(),
            ],
            &["hero".to_owned()],
        );
        let ordered: Vec<&str> = queue.iter().map(String::as_str).collect();
        assert_eq!(ordered, ["hero.png", "hero_glide.png", "alpha.png", "alpha_sneak.png"]);

        let (royal_rgba, _) = generate_builtin_cape("royal");
        let main_png = encode_png_rgba(64, 32, &royal_rgba).unwrap();
        let sneak_png = encode_png_rgba(64, 32, &royal_rgba).unwrap();
        let glide_png = encode_png_rgba(64, 32, &royal_rgba).unwrap();

        let mut capes = builtin_capes_map();
        let mut pending = HashMap::new();
        // Companion arrives BEFORE main:
        CapeScanJob::ingest_file_bytes("alpha_sneak.png", &sneak_png, &mut capes, &mut pending, None, || 0);
        assert!(!capes.contains_key("alpha"));
        CapeScanJob::ingest_file_bytes("alpha.png", &main_png, &mut capes, &mut pending, None, || 0);
        // Companion arrives AFTER main:
        CapeScanJob::ingest_file_bytes("alpha_glide.png", &glide_png, &mut capes, &mut pending, None, || 0);

        let alpha = capes.get("alpha").expect("alpha cape inserted");
        assert!(alpha.states[CapeState::Sneak.index()].is_some());
        assert!(alpha.states[CapeState::Glide.index()].is_some());
        assert!(alpha.states[CapeState::Swim.index()].is_none());
    }

    #[test]
    fn dynamic_textures_packs_minimal_upload_rect() {
        let mut tex = DynamicCapeTextures::default();
        let pixels = vec![0xAAu8; 64 * 32 * 4];
        tex.bind_dynamic_region("active", "dyn:test:0", 0, 0, 256, 128, 64, 32, &pixels);
        let (w, h, packed) = tex.packed_upload_region().expect("packed upload");
        assert_eq!((w, h), (64, 32));
        assert_eq!(packed.len(), 64 * 32 * 4);
    }
}
