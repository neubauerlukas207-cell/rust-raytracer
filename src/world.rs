//! Svět = primitiva + materiály + akcelerační struktura.

use crate::bvh::Bvh;
use crate::material::Material;
use crate::ray::Ray;
use crate::shapes::{HitRecord, Primitive};

#[derive(Debug, Clone)]
pub struct World {
    pub primitives: Vec<Primitive>,
    pub materials: Vec<Material>,
    bvh: Bvh,
    /// Primitiva bez obálky (roviny) – testují se vždy.
    unbounded: Vec<usize>,
    use_bvh: bool,
}

impl World {
    /// Postaví BVH. Každé primitivum musí odkazovat na existující materiál.
    pub fn new(primitives: Vec<Primitive>, materials: Vec<Material>) -> Self {
        assert!(
            primitives.iter().all(|p| p.material < materials.len()),
            "primitivum odkazuje na neexistující materiál"
        );
        let bvh = Bvh::build(&primitives);
        let unbounded = primitives
            .iter()
            .enumerate()
            .filter(|(_, p)| p.shape.bounding_box().is_none())
            .map(|(i, _)| i)
            .collect();
        World {
            primitives,
            materials,
            bvh,
            unbounded,
            use_bvh: true,
        }
    }

    /// Vypne BVH – každý paprsek se testuje se všemi primitivy (pro srovnání rychlosti).
    pub fn set_use_bvh(&mut self, enabled: bool) {
        self.use_bvh = enabled;
    }

    pub fn bvh(&self) -> &Bvh {
        &self.bvh
    }

    /// Nejbližší zásah paprsku v intervalu `(t_min, t_max)`.
    pub fn hit(&self, ray: &Ray, t_min: f64, t_max: f64) -> Option<HitRecord> {
        if !self.use_bvh {
            return self.hit_brute_force(ray, t_min, t_max);
        }
        let mut closest = self.bvh.hit(&self.primitives, ray, t_min, t_max);
        let mut t_max = closest.map_or(t_max, |h| h.t);
        for &i in &self.unbounded {
            if let Some(hit) = self.primitives[i].hit(ray, t_min, t_max, i) {
                t_max = hit.t;
                closest = Some(hit);
            }
        }
        closest
    }

    /// Referenční průchod všemi primitivy bez BVH (pro testy a srovnání).
    pub fn hit_brute_force(&self, ray: &Ray, t_min: f64, t_max: f64) -> Option<HitRecord> {
        let mut closest: Option<HitRecord> = None;
        let mut t_max = t_max;
        for (i, p) in self.primitives.iter().enumerate() {
            if let Some(hit) = p.hit(ray, t_min, t_max, i) {
                t_max = hit.t;
                closest = Some(hit);
            }
        }
        closest
    }
}
