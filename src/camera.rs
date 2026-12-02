//! Perspektivní kamera s hloubkou ostrosti (tenká čočka).

use crate::ray::Ray;
use crate::rng::Rng;
use crate::vec3::{Point3, Vec3};

#[derive(Debug, Clone, PartialEq)]
pub struct CameraParams {
    pub look_from: Point3,
    pub look_at: Point3,
    pub vup: Vec3,
    /// Svislý zorný úhel ve stupních.
    pub vfov: f64,
    /// Průměr clony; 0 = vše ostré.
    pub aperture: f64,
    /// Vzdálenost roviny ostrosti; `None` = vzdálenost k `look_at`.
    pub focus_dist: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct Camera {
    origin: Point3,
    lower_left: Point3,
    horizontal: Vec3,
    vertical: Vec3,
    u: Vec3,
    v: Vec3,
    lens_radius: f64,
}

impl Camera {
    pub fn new(p: &CameraParams, aspect: f64) -> Self {
        let h = (p.vfov.to_radians() / 2.0).tan();
        let viewport_height = 2.0 * h;
        let viewport_width = aspect * viewport_height;

        let w = (p.look_from - p.look_at).normalized();
        let u = p.vup.cross(w).normalized();
        let v = w.cross(u);

        let focus = p
            .focus_dist
            .unwrap_or_else(|| (p.look_from - p.look_at).length());
        let horizontal = u * (viewport_width * focus);
        let vertical = v * (viewport_height * focus);
        let lower_left = p.look_from - horizontal / 2.0 - vertical / 2.0 - w * focus;
        Camera {
            origin: p.look_from,
            lower_left,
            horizontal,
            vertical,
            u,
            v,
            lens_radius: p.aperture / 2.0,
        }
    }

    /// Paprsek pro bod obrazu `(s, t)`, kde `(0, 0)` je levý dolní roh
    /// a `(1, 1)` pravý horní.
    pub fn get_ray(&self, s: f64, t: f64, rng: &mut Rng) -> Ray {
        let offset = if self.lens_radius > 0.0 {
            let rd = rng.in_unit_disk() * self.lens_radius;
            self.u * rd.x + self.v * rd.y
        } else {
            Vec3::ZERO
        };
        let origin = self.origin + offset;
        let target = self.lower_left + self.horizontal * s + self.vertical * t;
        Ray::new(origin, target - origin)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params() -> CameraParams {
        CameraParams {
            look_from: Vec3::new(0.0, 0.0, 5.0),
            look_at: Vec3::ZERO,
            vup: Vec3::new(0.0, 1.0, 0.0),
            vfov: 90.0,
            aperture: 0.0,
            focus_dist: None,
        }
    }

    #[test]
    fn center_ray_points_at_target() {
        let cam = Camera::new(&params(), 2.0);
        let ray = cam.get_ray(0.5, 0.5, &mut Rng::new(0));
        let dir = ray.dir.normalized();
        assert!((dir - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-12);
        assert_eq!(ray.origin, Vec3::new(0.0, 0.0, 5.0));
    }

    #[test]
    fn corners_match_field_of_view_and_aspect() {
        // vfov 90° → na rovině ostrosti (vzdálenost 5) je půlvýška 5, při poměru 2:1 půlšířka 10
        let cam = Camera::new(&params(), 2.0);
        let ray = cam.get_ray(1.0, 1.0, &mut Rng::new(0));
        let corner = ray.at(1.0);
        assert!((corner - Vec3::new(10.0, 5.0, 0.0)).length() < 1e-9);
        let ray = cam.get_ray(0.0, 0.0, &mut Rng::new(0));
        assert!((ray.at(1.0) - Vec3::new(-10.0, -5.0, 0.0)).length() < 1e-9);
    }

    #[test]
    fn rays_through_aperture_converge_on_focus_plane() {
        let mut p = params();
        p.aperture = 1.0;
        let cam = Camera::new(&p, 1.0);
        let mut rng = Rng::new(9);
        for _ in 0..100 {
            let ray = cam.get_ray(0.3, 0.7, &mut rng);
            // všechny paprsky stejného pixelu se protnou v rovině ostrosti z = 0
            let t = -ray.origin.z / ray.dir.z;
            let hit = ray.at(t);
            assert!((hit.x + 2.0).abs() < 1e-9, "{hit:?}");
            assert!((hit.y - 2.0).abs() < 1e-9, "{hit:?}");
            assert!((ray.origin - p.look_from).length() <= 0.5 + 1e-12);
        }
    }
}
