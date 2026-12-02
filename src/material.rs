//! Materiály a fyzika odrazu a lomu.

use crate::ray::Ray;
use crate::rng::Rng;
use crate::shapes::HitRecord;
use crate::vec3::{Color, Vec3};

/// Barva povrchu v závislosti na texturových souřadnicích.
#[derive(Debug, Clone, PartialEq)]
pub enum Texture {
    Solid(Color),
    /// Šachovnice v souřadnicích (u, v). U roviny jsou to světové jednotky,
    /// u koule a quadu interval `[0, 1]`.
    Checker {
        even: Color,
        odd: Color,
        scale: f64,
    },
}

impl Texture {
    pub fn value(&self, u: f64, v: f64) -> Color {
        match self {
            Texture::Solid(c) => *c,
            Texture::Checker { even, odd, scale } => {
                let iu = (u / scale).floor() as i64;
                let iv = (v / scale).floor() as i64;
                if (iu + iv) & 1 == 0 { *even } else { *odd }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Material {
    /// Lambertovský (dokonale matný) povrch.
    Diffuse { albedo: Texture },
    /// Zrcadlový odraz; `fuzz` v `[0, 1]` rozmaže odraz (broušený kov).
    Metal { albedo: Color, fuzz: f64 },
    /// Dielektrikum s indexem lomu `ior`: lom podle Snellova zákona,
    /// poměr odrazu a lomu podle Fresnelových rovnic.
    Glass { ior: f64, tint: Color },
    /// Plošné světlo; vyzařuje na obě strany a paprsek dál neodráží.
    Emissive { color: Color, strength: f64 },
}

/// Výsledek rozptylu: útlum a nový paprsek.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scatter {
    pub attenuation: Color,
    pub ray: Ray,
}

impl Material {
    pub fn emitted(&self) -> Color {
        match self {
            Material::Emissive { color, strength } => *color * *strength,
            _ => Color::ZERO,
        }
    }

    /// Vybere směr dalšího paprsku. `None` znamená, že se paprsek pohltil.
    pub fn scatter(&self, ray_in: &Ray, hit: &HitRecord, rng: &mut Rng) -> Option<Scatter> {
        match self {
            Material::Diffuse { albedo } => {
                // n + náhodný jednotkový vektor dává kosinové rozložení kolem normály
                let mut dir = hit.normal + rng.unit_vector();
                if dir.near_zero() {
                    dir = hit.normal;
                }
                Some(Scatter {
                    attenuation: albedo.value(hit.u, hit.v),
                    ray: Ray::new(hit.point, dir),
                })
            }
            Material::Metal { albedo, fuzz } => {
                let reflected = reflect(ray_in.dir.normalized(), hit.normal);
                let dir = reflected + rng.unit_vector() * *fuzz;
                // rozmazaný odraz pod povrch se pohltí
                if dir.dot(hit.normal) <= 0.0 {
                    return None;
                }
                Some(Scatter {
                    attenuation: *albedo,
                    ray: Ray::new(hit.point, dir),
                })
            }
            Material::Glass { ior, tint } => {
                let eta = if hit.front_face { 1.0 / ior } else { *ior };
                let unit = ray_in.dir.normalized();
                let cos_i = (-unit).dot(hit.normal).min(1.0);
                let reflectance = fresnel_dielectric(cos_i, eta);
                let dir = match refract(unit, hit.normal, eta) {
                    Some(refracted) if rng.next_f64() >= reflectance => refracted,
                    _ => reflect(unit, hit.normal),
                };
                Some(Scatter {
                    attenuation: *tint,
                    ray: Ray::new(hit.point, dir),
                })
            }
            Material::Emissive { .. } => None,
        }
    }
}

/// Zrcadlový odraz vektoru `v` od plochy s jednotkovou normálou `n`.
pub fn reflect(v: Vec3, n: Vec3) -> Vec3 {
    v - n * (2.0 * v.dot(n))
}

/// Lom jednotkového vektoru `uv` na rozhraní s normálou `n` (proti `uv`).
/// `eta` je poměr indexů lomu `n_vstup / n_výstup`.
/// Při totálním odrazu vrací `None`.
pub fn refract(uv: Vec3, n: Vec3, eta: f64) -> Option<Vec3> {
    let cos_i = (-uv).dot(n).min(1.0);
    let sin2_t = eta * eta * (1.0 - cos_i * cos_i);
    if sin2_t > 1.0 {
        return None;
    }
    let perpendicular = (uv + n * cos_i) * eta;
    let parallel = n * -(1.0 - sin2_t).sqrt();
    Some(perpendicular + parallel)
}

/// Odrazivost rozhraní dvou dielektrik pro nepolarizované světlo
/// (přesné Fresnelovy rovnice). `cos_i` je kosinus úhlu dopadu,
/// `eta = n_vstup / n_výstup`. Při totálním odrazu vrací 1.
pub fn fresnel_dielectric(cos_i: f64, eta: f64) -> f64 {
    let cos_i = cos_i.clamp(0.0, 1.0);
    let sin2_t = eta * eta * (1.0 - cos_i * cos_i);
    if sin2_t >= 1.0 {
        return 1.0;
    }
    let cos_t = (1.0 - sin2_t).sqrt();
    let r_s = (eta * cos_i - cos_t) / (eta * cos_i + cos_t);
    let r_p = (cos_i - eta * cos_t) / (cos_i + eta * cos_t);
    0.5 * (r_s * r_s + r_p * r_p)
}

/// Schlickova aproximace Fresnelovy odrazivosti (pro porovnání v testech).
pub fn schlick(cos_i: f64, eta: f64) -> f64 {
    let r0 = ((1.0 - eta) / (1.0 + eta)).powi(2);
    r0 + (1.0 - r0) * (1.0 - cos_i).powi(5)
}
