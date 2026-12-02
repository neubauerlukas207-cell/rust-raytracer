//! Osově zarovnaný kvádr (AABB) – obálka objektů v BVH.

use crate::ray::Ray;
use crate::vec3::{Point3, Vec3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: Point3,
    pub max: Point3,
}

impl Aabb {
    /// Prázdná obálka – neutrální prvek pro [`Aabb::union`].
    pub const EMPTY: Aabb = Aabb {
        min: Vec3::splat(f64::INFINITY),
        max: Vec3::splat(f64::NEG_INFINITY),
    };

    /// Obálka dvou protilehlých rohů v libovolném pořadí.
    pub fn new(a: Point3, b: Point3) -> Self {
        Aabb {
            min: a.min(b),
            max: a.max(b),
        }
    }

    pub fn union(&self, o: &Aabb) -> Aabb {
        Aabb {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    pub fn grow(&self, p: Point3) -> Aabb {
        Aabb {
            min: self.min.min(p),
            max: self.max.max(p),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x || self.min.y > self.max.y || self.min.z > self.max.z
    }

    pub fn centroid(&self) -> Point3 {
        (self.min + self.max) * 0.5
    }

    pub fn extent(&self) -> Vec3 {
        self.max - self.min
    }

    pub fn surface_area(&self) -> f64 {
        if self.is_empty() {
            return 0.0;
        }
        let e = self.extent();
        2.0 * (e.x * e.y + e.y * e.z + e.z * e.x)
    }

    /// Rozšíří příliš tenké osy (rovinné objekty), aby obálka nebyla degenerovaná.
    pub fn pad(&self, delta: f64) -> Aabb {
        let e = self.extent();
        let grow = |len: f64| if len < delta { delta * 0.5 } else { 0.0 };
        let g = Vec3::new(grow(e.x), grow(e.y), grow(e.z));
        Aabb {
            min: self.min - g,
            max: self.max + g,
        }
    }

    /// Slab test. `inv_dir` jsou převrácené složky směru paprsku
    /// (počítají se jednou na paprsek). Vrací vzdálenost vstupu do obálky,
    /// pokud ji paprsek protne v intervalu `[t_min, t_max]`.
    pub fn hit_distance(&self, ray: &Ray, inv_dir: Vec3, t_min: f64, t_max: f64) -> Option<f64> {
        let mut t0 = t_min;
        let mut t1 = t_max;
        for axis in 0..3 {
            let mut near = (self.min[axis] - ray.origin[axis]) * inv_dir[axis];
            let mut far = (self.max[axis] - ray.origin[axis]) * inv_dir[axis];
            if inv_dir[axis] < 0.0 {
                std::mem::swap(&mut near, &mut far);
            }
            // f64::max/min ignorují NaN (0 * ∞ na hraně slabu), takže taková osa nic neořízne
            t0 = t0.max(near);
            t1 = t1.min(far);
            if t1 < t0 {
                return None;
            }
        }
        Some(t0)
    }

    pub fn hit(&self, ray: &Ray, t_min: f64, t_max: f64) -> bool {
        self.hit_distance(ray, ray.dir.recip(), t_min, t_max)
            .is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit_box() -> Aabb {
        Aabb::new(Vec3::new(-1.0, -1.0, -1.0), Vec3::new(1.0, 1.0, 1.0))
    }

    #[test]
    fn ray_through_box_reports_entry_distance() {
        let ray = Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 1.0));
        let t = unit_box()
            .hit_distance(&ray, ray.dir.recip(), 0.0, f64::INFINITY)
            .unwrap();
        assert!((t - 4.0).abs() < 1e-12);
    }

    #[test]
    fn ray_pointing_away_misses() {
        let ray = Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, -1.0));
        assert!(!unit_box().hit(&ray, 0.0, f64::INFINITY));
    }

    #[test]
    fn origin_inside_box_hits_at_t_min() {
        let ray = Ray::new(Vec3::ZERO, Vec3::new(0.3, -0.2, 0.9));
        let t = unit_box()
            .hit_distance(&ray, ray.dir.recip(), 0.001, f64::INFINITY)
            .unwrap();
        assert_eq!(t, 0.001);
    }

    #[test]
    fn axis_parallel_ray_outside_slab_misses() {
        // směr má nulové složky x a y → převrácené hodnoty jsou nekonečné
        let outside = Ray::new(Vec3::new(2.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 1.0));
        let inside = Ray::new(Vec3::new(0.5, 0.5, -5.0), Vec3::new(0.0, 0.0, 1.0));
        assert!(!unit_box().hit(&outside, 0.0, f64::INFINITY));
        assert!(unit_box().hit(&inside, 0.0, f64::INFINITY));
    }

    #[test]
    fn interval_limits_are_respected() {
        let ray = Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 1.0));
        // obálka začíná na t = 4 a končí na t = 6
        assert!(!unit_box().hit(&ray, 0.0, 3.9));
        assert!(!unit_box().hit(&ray, 6.1, 10.0));
        assert!(unit_box().hit(&ray, 5.0, 5.5));
    }

    #[test]
    fn diagonal_ray_just_missing_corner() {
        let b = unit_box();
        let hit = Ray::new(Vec3::new(-3.0, -3.0, 0.0), Vec3::new(1.0, 1.0, 0.0));
        let miss = Ray::new(Vec3::new(-3.0, -0.9, 0.0), Vec3::new(1.0, -1.0, 0.0));
        assert!(b.hit(&hit, 0.0, f64::INFINITY));
        assert!(!b.hit(&miss, 0.0, f64::INFINITY));
    }

    #[test]
    fn union_surface_area_and_padding() {
        let a = Aabb::new(Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0));
        let b = Aabb::new(Vec3::new(2.0, 0.0, 0.0), Vec3::new(3.0, 1.0, 1.0));
        let u = a.union(&b);
        assert_eq!(u.min, Vec3::ZERO);
        assert_eq!(u.max, Vec3::new(3.0, 1.0, 1.0));
        assert_eq!(u.surface_area(), 2.0 * (3.0 + 1.0 + 3.0));
        assert_eq!(Aabb::EMPTY.surface_area(), 0.0);
        assert_eq!(Aabb::EMPTY.union(&a), a);

        let flat = Aabb::new(Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0)).pad(0.01);
        assert!((flat.extent().y - 0.01).abs() < 1e-12);
        assert_eq!(flat.extent().x, 1.0);
    }
}
