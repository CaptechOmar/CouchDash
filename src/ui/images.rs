//! Poster cache: downloads and decodes on the image pool, uploads a few per frame, and
//! forgets the least recently drawn when it grows.
use super::jobs::{Jobs, Ticket};
use crate::core::{config::ServiceConfig, http::KeyAuth};
use crate::domain::api::get_bytes;
use crate::graphics::renderer::{Renderer, Texture};
use std::collections::HashMap;

pub enum Source {
    /// A path on a configured service (sent with its API key).
    Service(ServiceConfig, String),
    /// A TMDB image URL, fetched through Seerr's image proxy when Seerr offers one, else
    /// from TMDB directly. Either way it is only kept in memory.
    Tmdb(String, Option<ServiceConfig>),
    /// A TMDB company or network logo: drawn all white wherever it is see-through, so dark
    /// logos show on the dark page, as on Seerr's own site.
    TmdbLogo(String, Option<ServiceConfig>),
    /// Artwork from TVmaze or AniList (the transport only allows those hosts).
    Public(String),
}

struct Decoded {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    edge: [u8; 3],
}

enum Slot {
    Loading(Ticket<Result<Decoded, String>>),
    Decoded(Decoded),
    Ready(Texture),
    Failed,
}

pub struct Images {
    slots: HashMap<String, (Slot, u64)>,
    frame: u64,
    max_width: u32,
}

const LIMIT: usize = 240;

impl Default for Images {
    fn default() -> Self {
        Self {
            slots: HashMap::new(),
            frame: 0,
            max_width: 300,
        }
    }
}

fn decode(bytes: &[u8], max_width: u32, soften: bool) -> Result<Decoded, String> {
    let image = match decode_jpeg(bytes) {
        Some(image) => image,
        None => image::load_from_memory(bytes).map_err(|e| e.to_string())?,
    };
    let image = if image.width() > max_width {
        let height = (image.height() as f32 * max_width as f32 / image.width() as f32) as u32;
        image.resize_exact(
            max_width,
            height.max(1),
            image::imageops::FilterType::Triangle,
        )
    } else {
        image
    };
    // A few dozen pixels blurred a little; drawn large, the texture filter does the rest.
    let image = if soften { image.blur(1.2) } else { image };
    let rgba = image.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    let edge = left_colour(rgba.as_raw(), w, h);
    Ok(Decoded {
        width: w as u32,
        height: h as u32,
        rgba: rgba.into_raw(),
        edge,
    })
}

/// Recolours a logo the way Seerr's site does (a two-colour filter): the light parts of the
/// picture come out white and the dark parts nearly as dark as the tile, so a logo with detail
/// keeps it. A logo that is mostly dark is turned over first, so its body is the white part.
/// A picture without any transparency is left alone, and a flat one is simply white.
fn whiten(rgba: &mut [u8]) {
    if rgba.chunks_exact(4).all(|p| p[3] == 255) {
        return;
    }
    let luma = |p: &[u8]| {
        (0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2])) / 255.
    };
    let (mut lo, mut hi, mut sum, mut n) = (1f32, 0f32, 0f32, 0f32);
    for p in rgba.chunks_exact(4).filter(|p| p[3] > 128) {
        let l = luma(p);
        lo = lo.min(l);
        hi = hi.max(l);
        sum += l;
        n += 1.;
    }
    let flat = n == 0. || hi - lo < 0.15;
    let invert = !flat && sum / n < 0.5;
    const DARK: [f32; 3] = [38., 46., 60.];
    for p in rgba.chunks_exact_mut(4) {
        let mut k = if flat {
            1.
        } else {
            ((luma(p) - lo) / (hi - lo)).clamp(0., 1.)
        };
        if invert {
            k = 1. - k;
        }
        for (c, dark) in p[..3].iter_mut().zip(DARK) {
            *c = (dark + (255. - dark) * k) as u8;
        }
    }
}

/// Average colour of the left third of an RGBA picture, sampled sparsely.
fn left_colour(rgba: &[u8], w: usize, h: usize) -> [u8; 3] {
    let (mut sum, mut n) = ([0u64; 3], 0u64);
    for y in (0..h).step_by(4) {
        for x in (0..(w / 3).max(1)).step_by(4) {
            let at = (y * w + x) * 4;
            if let Some(px) = rgba.get(at..at + 3) {
                for c in 0..3 {
                    sum[c] += u64::from(px[c]);
                }
                n += 1;
            }
        }
    }
    let n = n.max(1);
    [(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8]
}

/// JPEGs go through jpeg-decoder: zune-jpeg (inside `image`) drops the colour of baseline
/// JPEGs whose components are stored in separate scans, which Radarr's resized posters
/// sometimes are, and draws them green. Returns `None` to fall back to `image`.
fn decode_jpeg(bytes: &[u8]) -> Option<image::DynamicImage> {
    use image::{DynamicImage, ImageBuffer};
    use jpeg_decoder::PixelFormat;
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut decoder = jpeg_decoder::Decoder::new(bytes);
    let pixels = decoder.decode().ok()?;
    let info = decoder.info()?;
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    Some(match info.pixel_format {
        PixelFormat::RGB24 => DynamicImage::ImageRgb8(ImageBuffer::from_raw(w, h, pixels)?),
        PixelFormat::L8 => DynamicImage::ImageLuma8(ImageBuffer::from_raw(w, h, pixels)?),
        PixelFormat::L16 => {
            let gray = pixels.chunks_exact(2).map(|c| c[0]).collect();
            DynamicImage::ImageLuma8(ImageBuffer::from_raw(w, h, gray)?)
        }
        PixelFormat::CMYK32 => {
            let rgb = pixels
                .chunks_exact(4)
                .flat_map(|c| {
                    let k = u16::from(c[3]);
                    [0, 1, 2].map(|i| (u16::from(c[i]) * k / 255) as u8)
                })
                .collect();
            DynamicImage::ImageRgb8(ImageBuffer::from_raw(w, h, rgb)?)
        }
    })
}

impl Images {
    /// The texture for `key`, starting a download the first time it is asked for.
    pub fn get(
        &mut self,
        jobs: &mut Jobs,
        key: &str,
        source: impl FnOnce() -> Option<Source>,
    ) -> Option<Texture> {
        self.get_sized(jobs, key, false, source)
    }

    /// A tiny, blurred copy of an image for page backgrounds. Keep `key` different from the
    /// sharp image's.
    pub fn get_soft(
        &mut self,
        jobs: &mut Jobs,
        key: &str,
        source: impl FnOnce() -> Option<Source>,
    ) -> Option<Texture> {
        self.get_sized(jobs, key, true, source)
    }

    fn get_sized(
        &mut self,
        jobs: &mut Jobs,
        key: &str,
        soft: bool,
        source: impl FnOnce() -> Option<Source>,
    ) -> Option<Texture> {
        if let Some((slot, used)) = self.slots.get_mut(key) {
            *used = self.frame;
            return match slot {
                Slot::Ready(texture) => Some(*texture),
                _ => None,
            };
        }
        let source = source()?;
        let logo = matches!(source, Source::TmdbLogo(..));
        // Backdrops are wide and drawn large; posters are small.
        let width = match &source {
            _ if soft => 48,
            Source::Tmdb(url, _) if url.contains("/w780/") => 780,
            _ => self.max_width,
        };
        let ticket = jobs.spawn_image(move |t| {
            let bytes = match source {
                Source::Service(config, path) => get_bytes(t, &config, &path, KeyAuth::Header)?,
                Source::Tmdb(url, proxy) | Source::TmdbLogo(url, proxy) => {
                    tmdb(t, &url, proxy.as_ref())?
                }
                Source::Public(url) => t.fetch_public(&url).map_err(|e| e.to_string())?,
            };
            let mut decoded = decode(&bytes, width, soft)?;
            if logo {
                whiten(&mut decoded.rgba);
            }
            Ok(decoded)
        });
        self.slots
            .insert(key.to_owned(), (Slot::Loading(ticket), self.frame));
        None
    }

    /// Collects finished downloads and uploads a few textures (uploads are not free on a TV).
    pub fn frame(&mut self, jobs: &mut Jobs, renderer: &mut Renderer) {
        self.frame += 1;
        // Uploads stall a frame on a TV, so a frame takes a few bytes' worth, not a fixed count.
        let mut budget: usize = 1_500_000;
        for (slot, _) in self.slots.values_mut() {
            if let Slot::Loading(ticket) = slot
                && let Some(result) = jobs.take(ticket)
            {
                *slot = match result {
                    Ok(decoded) => Slot::Decoded(decoded),
                    Err(_) => Slot::Failed,
                };
            }
            if budget > 0
                && let Slot::Decoded(d) = slot
            {
                budget = budget.saturating_sub(d.rgba.len());
                let mut texture = renderer.upload(d.width, d.height, &d.rgba);
                texture.edge = d.edge;
                *slot = Slot::Ready(texture);
            }
        }
        if self.slots.len() > LIMIT {
            let mut ready: Vec<(String, u64)> = self
                .slots
                .iter()
                .filter(|(_, (slot, used))| {
                    !matches!(slot, Slot::Loading(_)) && *used + 2 < self.frame
                })
                .map(|(k, (_, used))| (k.clone(), *used))
                .collect();
            ready.sort_by_key(|(_, used)| *used);
            for (key, _) in ready.into_iter().take(self.slots.len() - LIMIT) {
                if let Some((Slot::Ready(texture), _)) = self.slots.remove(&key) {
                    renderer.delete(texture);
                }
            }
        }
    }

    /// Forgets failed downloads so they are tried again (after settings change).
    pub fn retry_failed(&mut self) {
        self.slots
            .retain(|_, (slot, _)| !matches!(slot, Slot::Failed));
    }
}

/// Whether Seerr's `/imageproxy` answered before: 0 unknown, 1 yes, 2 no.
static PROXY: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// `https://image.tmdb.org/t/p/original/x.jpg` → `/t/p/w300/x.jpg` (posters never need more; a `w780` backdrop keeps its size).
pub fn tmdb_path(url: &str) -> Option<String> {
    let path = url.strip_prefix("https://image.tmdb.org")?;
    let file = path.rsplit('/').next()?;
    // Backdrops are wide, so they keep their 780 px size; everything else is a poster.
    let size = if path.starts_with("/t/p/w780/") {
        "w780"
    } else {
        "w300"
    };
    (!file.is_empty() && !path.contains("..")).then(|| format!("/t/p/{size}/{file}"))
}

fn tmdb(
    t: &dyn crate::core::http::Transport,
    url: &str,
    proxy: Option<&ServiceConfig>,
) -> Result<Vec<u8>, String> {
    use std::sync::atomic::Ordering;
    let path = tmdb_path(url).ok_or("Not a TMDB image")?;
    if let Some(config) = proxy
        && PROXY.load(Ordering::Relaxed) != 2
    {
        match get_bytes(
            t,
            config,
            &format!("/imageproxy/tmdb{path}"),
            KeyAuth::Header,
        ) {
            Ok(bytes) if image::guess_format(&bytes).is_ok() => {
                PROXY.store(1, Ordering::Relaxed);
                return Ok(bytes);
            }
            // Only give up on the proxy if it never worked (a single missing image is not a
            // reason to stop using it).
            _ if PROXY.load(Ordering::Relaxed) == 0 => PROXY.store(2, Ordering::Relaxed),
            _ => {}
        }
    }
    t.fetch_public(&format!("https://image.tmdb.org{path}"))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tmdb_urls_shrink_to_poster_size() {
        assert_eq!(
            tmdb_path("https://image.tmdb.org/t/p/original/abc.jpg").as_deref(),
            Some("/t/p/w300/abc.jpg")
        );
        assert_eq!(tmdb_path("https://example.com/a.jpg"), None);
        assert_eq!(tmdb_path("https://image.tmdb.org/t/p/w300/../x"), None);
    }
}
