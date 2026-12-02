//! Sledování cest (path tracing) a paralelní render obrazu.

use crate::camera::Camera;
use crate::ray::Ray;
use crate::rng::Rng;
use crate::scene::Scene;
use crate::vec3::{Color, Vec3};
use crate::world::World;
use rayon::prelude::*;
use serde::Deserialize;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Minimální vzdálenost dalšího zásahu – brání „self-intersection“ (shadow acne).
pub const T_MIN: f64 = 1e-4;
/// Od kolikátého odrazu se cesty náhodně ukončují (ruská ruleta).
const ROULETTE_START: u32 = 4;

/// Barva prostředí pro paprsky, které nic nezasáhly.
#[derive(Debug, Clone, PartialEq)]
pub enum Background {
    Solid(Color),
    /// Přechod podle výšky směru: `bottom` při pohledu dolů, `top` nahoru.
    Gradient {
        bottom: Color,
        top: Color,
    },
}

impl Background {
    pub fn sample(&self, dir: Vec3) -> Color {
        match self {
            Background::Solid(c) => *c,
            Background::Gradient { bottom, top } => {
                let t = 0.5 * (dir.normalized().y + 1.0);
                bottom.lerp(*top, t)
            }
        }
    }
}

/// Převod lineárního HDR obrazu na 8 bitů.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToneMap {
    /// Hodnoty nad 1 se jen oříznou.
    #[default]
    Clamp,
    /// Filmová křivka ACES (aproximace K. Narkowicze) – jemně stlačí světla.
    Aces,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderSettings {
    pub width: u32,
    pub height: u32,
    /// Počet vzorků (cest) na pixel.
    pub samples: u32,
    pub max_depth: u32,
    pub seed: u64,
    pub exposure: f64,
    pub tonemap: ToneMap,
    /// Volitelné omezení jasu jednoho vzorku proti „fireflies“.
    pub sample_clamp: Option<f64>,
}

impl Default for RenderSettings {
    fn default() -> Self {
        RenderSettings {
            width: 400,
            height: 225,
            samples: 64,
            max_depth: 16,
            seed: 1,
            exposure: 1.0,
            tonemap: ToneMap::Clamp,
            sample_clamp: None,
        }
    }
}

/// Lineární HDR obraz, řádek 0 je nahoře.
#[derive(Debug, Clone, PartialEq)]
pub struct Framebuffer {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Color>,
}

impl Framebuffer {
    pub fn get(&self, x: usize, y: usize) -> Color {
        self.pixels[y * self.width + x]
    }

    pub fn average(&self) -> Color {
        let sum = self.pixels.iter().fold(Color::ZERO, |acc, &c| acc + c);
        sum / self.pixels.len().max(1) as f64
    }

    /// RGB8 v sRGB po expozici a tónovém mapování.
    pub fn encode_rgb8(&self, exposure: f64, tonemap: ToneMap) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.pixels.len() * 3);
        for &c in &self.pixels {
            for channel in [c.x, c.y, c.z] {
                out.push(encode_channel(channel * exposure, tonemap));
            }
        }
        out
    }

    pub fn save_png(
        &self,
        path: &Path,
        exposure: f64,
        tonemap: ToneMap,
    ) -> Result<(), image::ImageError> {
        let bytes = self.encode_rgb8(exposure, tonemap);
        let img = image::RgbImage::from_raw(self.width as u32, self.height as u32, bytes)
            .expect("velikost bufferu odpovídá rozměrům");
        img.save_with_format(path, image::ImageFormat::Png)
    }
}

fn aces(x: f64) -> f64 {
    (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)
}

fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.003_130_8 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Jeden kanál lineární barvy → sRGB bajt.
pub fn encode_channel(value: f64, tonemap: ToneMap) -> u8 {
    let v = if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    };
    let mapped = match tonemap {
        ToneMap::Clamp => v,
        ToneMap::Aces => aces(v),
    };
    (linear_to_srgb(mapped.clamp(0.0, 1.0)) * 255.0).round() as u8
}

/// Radiance přicházející po paprsku `ray` (jedna náhodná cesta).
pub fn trace(
    world: &World,
    background: &Background,
    ray: Ray,
    max_depth: u32,
    rng: &mut Rng,
) -> Color {
    let mut radiance = Color::ZERO;
    let mut throughput = Color::ONE;
    let mut ray = ray;
    for depth in 0..max_depth {
        let Some(hit) = world.hit(&ray, T_MIN, f64::INFINITY) else {
            radiance += throughput * background.sample(ray.dir);
            break;
        };
        let material = &world.materials[hit.material];
        radiance += throughput * material.emitted();
        let Some(scatter) = material.scatter(&ray, &hit, rng) else {
            break;
        };
        throughput *= scatter.attenuation;
        ray = scatter.ray;

        // ruská ruleta: tmavé cesty ukončí s pravděpodobností úměrnou útlumu,
        // přeživší zesílí – odhad zůstává nestranný
        if depth >= ROULETTE_START {
            let survive = throughput.max_component().min(1.0);
            if survive < 1.0 {
                if rng.next_f64() >= survive {
                    break;
                }
                throughput /= survive;
            }
        }
    }
    radiance
}

fn clamp_sample(c: Color, limit: Option<f64>) -> Color {
    if !c.is_finite() {
        return Color::ZERO;
    }
    match limit {
        Some(max) if c.max_component() > max => c * (max / c.max_component()),
        _ => c,
    }
}

/// Vyrenderuje scénu do lineárního bufferu.
pub fn render(scene: &Scene) -> Framebuffer {
    render_with_progress(scene, |_| {})
}

/// Jako [`render`], po každém dokončeném řádku zavolá `on_row(počet hotových řádků)`.
///
/// Řádky se počítají paralelně (rayon). Každý pixel má vlastní generátor
/// odvozený ze seedu a souřadnic, takže výsledek nezávisí na počtu vláken.
pub fn render_with_progress<F>(scene: &Scene, on_row: F) -> Framebuffer
where
    F: Fn(usize) + Sync,
{
    let settings = &scene.settings;
    let width = settings.width as usize;
    let height = settings.height as usize;
    let camera = Camera::new(&scene.camera, width as f64 / height as f64);
    let done = AtomicUsize::new(0);

    let mut pixels = vec![Color::ZERO; width * height];
    pixels
        .par_chunks_mut(width)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, pixel) in row.iter_mut().enumerate() {
                let mut rng = Rng::for_pixel(settings.seed, x, y);
                let mut sum = Color::ZERO;
                for _ in 0..settings.samples {
                    let s = (x as f64 + rng.next_f64()) / width as f64;
                    let t = 1.0 - (y as f64 + rng.next_f64()) / height as f64;
                    let ray = camera.get_ray(s, t, &mut rng);
                    let c = trace(
                        &scene.world,
                        &scene.background,
                        ray,
                        settings.max_depth,
                        &mut rng,
                    );
                    sum += clamp_sample(c, settings.sample_clamp);
                }
                *pixel = sum / settings.samples as f64;
            }
            on_row(done.fetch_add(1, Ordering::Relaxed) + 1);
        });

    Framebuffer {
        width,
        height,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srgb_encoding_endpoints_and_midtone() {
        assert_eq!(encode_channel(0.0, ToneMap::Clamp), 0);
        assert_eq!(encode_channel(1.0, ToneMap::Clamp), 255);
        assert_eq!(encode_channel(7.0, ToneMap::Clamp), 255);
        // 18% šedá: lineárně 0.18, v sRGB 117.6 / 255
        assert_eq!(encode_channel(0.18, ToneMap::Clamp), 118);
        assert_eq!(encode_channel(f64::NAN, ToneMap::Clamp), 0);
        assert_eq!(encode_channel(-1.0, ToneMap::Clamp), 0);
    }

    #[test]
    fn aces_is_monotonic_and_compresses_highlights() {
        let mut prev = 0;
        for i in 0..200 {
            let v = encode_channel(i as f64 * 0.1, ToneMap::Aces);
            assert!(v >= prev);
            prev = v;
        }
        assert!(encode_channel(1.0, ToneMap::Aces) < 255);
        assert_eq!(encode_channel(100.0, ToneMap::Aces), 255);
    }

    #[test]
    fn gradient_background_interpolates_by_height() {
        let bg = Background::Gradient {
            bottom: Color::ZERO,
            top: Color::ONE,
        };
        assert_eq!(bg.sample(Vec3::new(0.0, 1.0, 0.0)), Color::ONE);
        assert_eq!(bg.sample(Vec3::new(0.0, -3.0, 0.0)), Color::ZERO);
        assert_eq!(bg.sample(Vec3::new(5.0, 0.0, 0.0)), Color::splat(0.5));
    }

    #[test]
    fn sample_clamp_limits_brightness_and_drops_nan() {
        let c = clamp_sample(Color::new(8.0, 4.0, 0.0), Some(2.0));
        assert_eq!(c, Color::new(2.0, 1.0, 0.0));
        assert_eq!(
            clamp_sample(Color::new(f64::NAN, 0.0, 0.0), None),
            Color::ZERO
        );
        assert_eq!(clamp_sample(Color::splat(3.0), None), Color::splat(3.0));
    }
}
