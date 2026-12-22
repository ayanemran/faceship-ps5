//! The title's pictures for the PS5's home screen, made on the player's PC from their own game files:
//! ps5-art <extracted> <sce_sys> [HD texture pack]
//! writes icon0.png (512x512) and the 4K backgrounds pic0.dds and pic1.dds. None of it is the kit's to share.

use sb4_formats::{gxtex, hd};
use std::path::Path;

/// Colours from 0 to 1, their own (not multiplied by the opacity, which comes last).
struct Picture {
    w: usize,
    h: usize,
    px: Vec<[f32; 4]>,
}

/// The texture called `name` in one of the game's files, or the HD pack's copy of it.
fn texture(game: &Path, file: &str, name: &str) -> Result<Picture, String> {
    let bytes = std::fs::read(game.join("files").join(file)).map_err(|e| format!("{file}: {e}"))?;
    let found = sb4_assets::textures::textures_in(file, bytes).into_iter().find(|t| t.name == name);
    let t = found.ok_or_else(|| format!("{file} has no {name}"))?;
    let (w, h, rgba) = hd::copy_of(t.format, t.width, t.height, &t.data)
        .or_else(|| Some((t.width, t.height, gxtex::decode(t.format, t.width, t.height, &t.data, None)?)))
        .ok_or_else(|| format!("{file}: {name} could not be read"))?;
    let px = rgba.chunks_exact(4).map(|p| [0, 1, 2, 3].map(|c| f32::from(p[c]) / 255.0)).collect();
    Ok(Picture { w: w as usize, h: h as usize, px })
}

impl Picture {
    fn new(w: usize, h: usize, colour: impl Fn(f32, f32) -> [f32; 3]) -> Picture {
        let at = |i: usize| colour((i % w) as f32 / w as f32, (i / w) as f32 / h as f32);
        Picture { w, h, px: (0..w * h).map(|i| at(i)).map(|c| [c[0], c[1], c[2], 1.0]).collect() }
    }

    /// Smoothly between texels (Catmull-Rom), or an average of them where drawn smaller; sides repeat
    /// where `around`, and nothing is beyond the picture otherwise.
    fn sample(&self, x: f32, y: f32, step: f32, around: bool) -> [f32; 4] {
        let wide = step.max(1.0);
        let weight = |d: f32| {
            let d = (d / wide).abs();
            if d < 1.0 { 1.5 * d * d * d - 2.5 * d * d + 1.0 } else if d < 2.0 { -0.5 * d * d * d + 2.5 * d * d - 4.0 * d + 2.0 } else { 0.0 }
        };
        let reach = |v: f32| (v - 0.5 - 2.0 * wide).ceil() as i64..=(v - 0.5 + 2.0 * wide).floor() as i64;
        let (mut sum, mut all) = ([0.0; 4], 0.0);
        for ty in reach(y) {
            for tx in reach(x) {
                let k = weight(tx as f32 + 0.5 - x) * weight(ty as f32 + 0.5 - y);
                all += k;
                let tx = if around { tx.rem_euclid(self.w as i64) } else { tx };
                if tx < 0 || tx >= self.w as i64 || ty < 0 || ty >= self.h as i64 {
                    continue;
                }
                let p = self.px[ty as usize * self.w + tx as usize];
                (0..3).for_each(|c| sum[c] += k * p[c] * p[3]);
                sum[3] += k * p[3];
            }
        }
        if sum[3] <= 1e-4 || all == 0.0 {
            return [0.0; 4];
        }
        [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], sum[3] / all].map(|v| v.clamp(0.0, 1.0))
    }

    /// Lays `top` over this, its middle at (`x`, `y`) and `wide` across; `paint` may change each of its
    /// colours, given how far down it is.
    fn lay(&mut self, top: &Picture, (x, y): (f32, f32), wide: f32, around: bool, paint: impl Fn([f32; 4], f32) -> [f32; 4] + Sync) {
        let step = top.w as f32 / wide;
        let (left, up, high) = (x - wide / 2.0, y - top.h as f32 / step / 2.0, top.h as f32 / step);
        let w = self.w;
        let rows = std::thread::available_parallelism().map_or(1, |n| self.h.div_ceil(n.get())).max(1);
        std::thread::scope(|s| {
            for (part, px) in self.px.chunks_mut(rows * w).enumerate() {
                let paint = &paint;
                s.spawn(move || {
                    for (i, under) in px.iter_mut().enumerate() {
                        let (px, py) = ((i % w) as f32 + 0.5, (part * rows + i / w) as f32 + 0.5);
                        if py < up - 2.0 || py > up + high + 2.0 || !around && (px < left - 2.0 || px > left + wide + 2.0) {
                            continue;
                        }
                        let p = paint(top.sample((px - left) * step, (py - up) * step, step, around), (py - up) / high);
                        (0..3).for_each(|c| under[c] += (p[c] - under[c]) * p[3]);
                    }
                });
            }
        });
    }

    /// As bytes, with a little noise under one step so that the sky has no bands.
    fn rgb(&self) -> Vec<[u8; 3]> {
        let mut n = 0x9E37_79B9u32;
        let mut noise = || {
            (n ^= n << 13, n ^= n >> 17, n ^= n << 5);
            n as f32 / u32::MAX as f32
        };
        self.px.iter().map(|p| { let d = noise(); [0, 1, 2].map(|c| (p[c] * 255.0 + d).min(255.0) as u8) }).collect()
    }
}

/// The sky of the game's own save banner, its clouds, the logo and the Luma beside it.
fn paint(game: &Path, w: usize, h: usize, logo_at: (f32, f32), logo_wide: f32) -> Result<Picture, String> {
    let (top, low) = ([0.05, 0.25, 0.72], [0.45, 0.78, 0.98]);
    let mut out = Picture::new(w, h, |_, y| [0, 1, 2].map(|c| top[c] + (low[c] - top[c]) * y.powf(1.2)));
    let (fw, fh) = (w as f32, h as f32);
    let clouds = texture(game, "ObjectData/BeyondTitleSky.arc", "GoodWeatherCloud")?;
    // Far ones, fainter and in the sky's colour, then near ones along the bottom.
    let far = fh * 1.1;
    out.lay(&clouds, (fw * 0.3, fh - far * 0.32), far, true, |p, _| [p[0] * 0.5 + 0.42, p[1] * 0.4 + 0.58, 1.0, p[3] * 0.45]);
    let near = fh * 1.5;
    out.lay(&clouds, (fw * 0.55, fh - near * 0.12), near, true, |p, _| [p[0] * 0.45 + 0.55, p[1] * 0.32 + 0.68, p[2] * 0.2 + 0.8, p[3]]);
    let glow = texture(game, "LayoutData/TitleLogo.arc", "MyTitleLogoBloom.tpl")?;
    out.lay(&glow, logo_at, logo_wide * 1.7, false, |p, _| [1.0, 1.0, 1.0, p[3] * 0.55]);
    let logo = texture(game, "LayoutData/TitleLogo.arc", "MyTitleLogo.tpl")?;
    let shadow = (logo_at.0 + logo_wide * 0.008, logo_at.1 + logo_wide * 0.02);
    out.lay(&logo, shadow, logo_wide, false, |p, _| [0.02, 0.08, 0.25, p[3] * 0.35]);
    out.lay(&logo, logo_at, logo_wide, false, |p, _| p);
    let luma = texture(game, "LayoutData/TitleLogo.arc", "MyTitleLogoTico.tpl")?;
    out.lay(&luma, (logo_at.0 + logo_wide * 0.43, logo_at.1 - logo_wide * 0.2), logo_wide * 0.2, false, |p, _| p);
    Ok(out)
}

fn crc(d: &[u8]) -> u32 {
    !d.iter().fold(!0u32, |c, &b| (0..8).fold(c ^ u32::from(b), |c, _| if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 }))
}

/// A PNG whose data is stored, not packed: 770 KB, and no library needed.
fn png(w: usize, h: usize, rgb: &[[u8; 3]]) -> Vec<u8> {
    let raw: Vec<u8> = rgb.chunks_exact(w).flat_map(|row| std::iter::once(0).chain(row.iter().flatten().copied())).collect();
    let mut z = vec![0x78, 0x01];
    let parts = raw.chunks(65535).count();
    for (i, part) in raw.chunks(65535).enumerate() {
        z.push(u8::from(i + 1 == parts));
        z.extend((part.len() as u16).to_le_bytes());
        z.extend((!(part.len() as u16)).to_le_bytes());
        z.extend(part);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), &v| { let a = (a + u32::from(v)) % 65521; (a, (b + a) % 65521) });
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let head = [&(w as u32).to_be_bytes()[..], &(h as u32).to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    for (kind, data) in [(b"IHDR", &head), (b"IDAT", &z), (b"IEND", &Vec::new())] {
        let body = [&kind[..], data].concat();
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    }
    out
}

/// One 4x4 block in BC7's mode 6: two colours of 8 bits a channel and 16 steps between them.
fn bc7(block: &[[u8; 3]; 16]) -> [u8; 16] {
    const STEPS: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
    let p = block.map(|t| t.map(f32::from));
    let mean = [0, 1, 2].map(|c| p.iter().map(|t| t[c]).sum::<f32>() / 16.0);
    let off = p.map(|t| [t[0] - mean[0], t[1] - mean[1], t[2] - mean[2]]);
    let dot = |a: &[f32; 3], b: &[f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    // The direction the block's colours vary along the most.
    let mut axis = *off.iter().max_by(|a, b| dot(a, a).total_cmp(&dot(b, b))).unwrap();
    for _ in 0..6 {
        let next = off.iter().fold([0.0; 3], |s, t| { let d = dot(t, &axis); [s[0] + d * t[0], s[1] + d * t[1], s[2] + d * t[2]] });
        let long = dot(&next, &next).sqrt();
        if long < 1e-3 { break }
        axis = next.map(|v| v / long);
    }
    let long = dot(&axis, &axis).sqrt().max(1e-6);
    axis = axis.map(|v| v / long);
    let (lo, hi) = off.iter().map(|t| dot(t, &axis)).fold((f32::MAX, f32::MIN), |(l, h), d| (l.min(d), h.max(d)));
    // (The lowest bit is shared by all four channels, and the opacity needs it set to be whole.)
    let end = |d: f32| [0, 1, 2].map(|c| (((mean[c] + axis[c] * d).clamp(0.0, 255.0) / 2.0) as i32).min(127));
    let choose = |a: [i32; 3], b: [i32; 3]| {
        let shades = STEPS.map(|s| [0, 1, 2].map(|c| ((64 - s) * (a[c] << 1 | 1) + s * (b[c] << 1 | 1) + 32) >> 6));
        block.map(|t| {
            let miss = |s: &[i32; 3]| (0..3).map(|c| (s[c] - i32::from(t[c])).pow(2)).sum::<i32>();
            (0..16).min_by_key(|&i| miss(&shades[i])).unwrap()
        })
    };
    let (mut a, mut b) = (end(lo), end(hi));
    let mut index = choose(a, b);
    if index[0] > 7 {
        std::mem::swap(&mut a, &mut b);
        index = index.map(|i| 15 - i);
    }
    let (mut bits, mut at) = (1u128 << 6, 7);
    let mut put = |v: u128, n: u32| { bits |= v << at; at += n };
    (0..3).for_each(|c| { put(a[c] as u128, 7); put(b[c] as u128, 7) });
    (put(127, 7), put(127, 7), put(1, 1), put(1, 1));
    index.iter().enumerate().for_each(|(i, &v)| put(v as u128, if i == 0 { 3 } else { 4 }));
    bits.to_le_bytes()
}

/// A DDS file as the PS5's other titles have them: BC7, one level.
fn dds(w: usize, h: usize, rgb: &[[u8; 3]]) -> Vec<u8> {
    let mut head = [0u32; 37];
    head[0] = u32::from_le_bytes(*b"DDS ");
    (head[1], head[2], head[3], head[4], head[5]) = (124, 0xA1007, h as u32, w as u32, (w * h) as u32);
    (head[6], head[7]) = (1, 1);
    (head[19], head[20], head[21]) = (32, 4, u32::from_le_bytes(*b"DX10"));
    (head[27], head[32], head[33], head[35], head[36]) = (0x1000, 98, 3, 1, 1);
    let mut out: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
    for y in (0..h).step_by(4) {
        for x in (0..w).step_by(4) {
            out.extend(bc7(&std::array::from_fn(|i| rgb[(y + i / 4) * w + x + i % 4])));
        }
    }
    out
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [game, out, pack @ ..] = &args[..] else { return Err("ps5-art <extracted> <sce_sys> [HD texture pack]".into()) };
    let (game, out) = (Path::new(game), Path::new(out));
    hd::use_pack(pack.first().map(Path::new));
    let write = |name: &str, bytes: Vec<u8>| std::fs::write(out.join(name), bytes).map_err(|e| format!("{name}: {e}"));
    let icon = paint(game, 512, 512, (256.0, 232.0), 476.0)?;
    write("icon0.png", png(512, 512, &icon.rgb()))?;
    // (The home screen writes the game's name and its buttons over the left and the bottom.)
    let wide = paint(game, 3840, 2160, (2600.0, 860.0), 1760.0)?;
    let wide = dds(3840, 2160, &wide.rgb());
    write("pic0.dds", wide.clone())?;
    write("pic1.dds", wide)
}

fn main() {
    if let Err(e) = run() {
        eprintln!("The home screen's pictures were not made: {e}");
        std::process::exit(1);
    }
}
