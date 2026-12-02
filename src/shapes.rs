//! Geometrická primitiva: koule, obdélník (quad) a nekonečná rovina.

use crate::aabb::Aabb;
use crate::ray::Ray;
use crate::vec3::{Point3, Vec3};
use std::f64::consts::PI;

/// Zásah samotné geometrie, ještě bez materiálu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceHit {
    pub t: f64,
    pub point: Point3,
    /// Normála směřující ven z objektu (jednotková).
    pub outward_normal: Vec3,
    pub u: f64,
    pub v: f64,
}

/// Úplný záznam o zásahu, jak ho dostává materiál.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitRecord {
    pub t: f64,
    pub point: Point3,
    /// Jednotková normála vždy proti směru paprsku.
    pub normal: Vec3,
    /// Zasáhl paprsek vnější stranu povrchu?
    pub front_face: bool,
    pub u: f64,
    pub v: f64,
    pub material: usize,
    /// Index primitiva ve scéně.
    pub primitive: usize,
}

impl HitRecord {
    pub fn new(ray: &Ray, hit: SurfaceHit, material: usize, primitive: usize) -> Self {
        let front_face = ray.dir.dot(hit.outward_normal) < 0.0;
        let normal = if front_face {
            hit.outward_normal
        } else {
            -hit.outward_normal
        };
        HitRecord {
            t: hit.t,
            point: hit.point,
            normal,
            front_face,
            u: hit.u,
            v: hit.v,
            material,
            primitive,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sphere {
    pub center: Point3,
    pub radius: f64,
}

impl Sphere {
    pub fn new(center: Point3, radius: f64) -> Self {
        Sphere { center, radius }
    }

    pub fn hit(&self, ray: &Ray, t_min: f64, t_max: f64) -> Option<SurfaceHit> {
        // |o + t d - c|² = r²  →  a t² - 2 h t + c = 0
        let oc = self.center - ray.origin;
        let a = ray.dir.length_squared();
        let h = ray.dir.dot(oc);
        let c = oc.length_squared() - self.radius * self.radius;
        let discriminant = h * h - a * c;
        if discriminant < 0.0 {
            return None;
        }
        let sqrt_d = discriminant.sqrt();
        let mut t = (h - sqrt_d) / a;
        if t <= t_min || t >= t_max {
            t = (h + sqrt_d) / a;
            if t <= t_min || t >= t_max {
                return None;
            }
        }
        let point = ray.at(t);
        let outward_normal = (point - self.center) / self.radius;
        // sférické souřadnice pro textury: u podle délky, v podle šířky
        let theta = (-outward_normal.y).clamp(-1.0, 1.0).acos();
        let phi = (-outward_normal.z).atan2(outward_normal.x) + PI;
        Some(SurfaceHit {
            t,
            point,
            outward_normal,
            u: phi / (2.0 * PI),
            v: theta / PI,
        })
    }

    pub fn bounding_box(&self) -> Aabb {
        let r = Vec3::splat(self.radius.abs());
        Aabb::new(self.center - r, self.center + r)
    }
}

/// Rovnoběžník s rohem `corner` a hranami `u`, `v`.
/// Normála je `u × v`, takže pořadí hran určuje „přední“ stranu.
#[derive(Debug, Clone, PartialEq)]
pub struct Quad {
    pub corner: Point3,
    pub u: Vec3,
    pub v: Vec3,
    normal: Vec3,
    d: f64,
    w: Vec3,
}

impl Quad {
    /// Vrací `None`, pokud jsou hrany rovnoběžné (degenerovaný quad).
    pub fn new(corner: Point3, u: Vec3, v: Vec3) -> Option<Self> {
        let n = u.cross(v);
        if n.length_squared() < 1e-20 {
            return None;
        }
        let normal = n.normalized();
        Some(Quad {
            corner,
            u,
            v,
            normal,
            d: normal.dot(corner),
            w: n / n.dot(n),
        })
    }

    pub fn normal(&self) -> Vec3 {
        self.normal
    }

    pub fn hit(&self, ray: &Ray, t_min: f64, t_max: f64) -> Option<SurfaceHit> {
        let denom = self.normal.dot(ray.dir);
        if denom.abs() < 1e-12 {
            return None; // paprsek je s rovinou rovnoběžný
        }
        let t = (self.d - self.normal.dot(ray.origin)) / denom;
        if t <= t_min || t >= t_max {
            return None;
        }
        let point = ray.at(t);
        // souřadnice bodu v bázi (u, v)
        let planar = point - self.corner;
        let alpha = self.w.dot(planar.cross(self.v));
        let beta = self.w.dot(self.u.cross(planar));
        if !(0.0..=1.0).contains(&alpha) || !(0.0..=1.0).contains(&beta) {
            return None;
        }
        Some(SurfaceHit {
            t,
            point,
            outward_normal: self.normal,
            u: alpha,
            v: beta,
        })
    }

    pub fn bounding_box(&self) -> Aabb {
        let c = self.corner;
        Aabb::new(c, c + self.u + self.v)
            .union(&Aabb::new(c + self.u, c + self.v))
            .pad(1e-4)
    }
}

/// Nekonečná rovina. Nemá obálku, proto se do BVH nedává.
#[derive(Debug, Clone, PartialEq)]
pub struct Plane {
    pub point: Point3,
    normal: Vec3,
    tangent: Vec3,
    bitangent: Vec3,
}

impl Plane {
    /// Vrací `None` pro nulovou normálu.
    pub fn new(point: Point3, normal: Vec3) -> Option<Self> {
        if normal.near_zero() {
            return None;
        }
        let normal = normal.normalized();
        // libovolná ortonormální báze roviny pro texturové souřadnice
        let helper = if normal.x.abs() > 0.9 {
            Vec3::new(0.0, 1.0, 0.0)
        } else {
            Vec3::new(1.0, 0.0, 0.0)
        };
        let bitangent = normal.cross(helper).normalized();
        let tangent = bitangent.cross(normal);
        Some(Plane {
            point,
            normal,
            tangent,
            bitangent,
        })
    }

    pub fn normal(&self) -> Vec3 {
        self.normal
    }

    pub fn hit(&self, ray: &Ray, t_min: f64, t_max: f64) -> Option<SurfaceHit> {
        let denom = self.normal.dot(ray.dir);
        if denom.abs() < 1e-12 {
            return None;
        }
        let t = (self.point - ray.origin).dot(self.normal) / denom;
        if t <= t_min || t >= t_max {
            return None;
        }
        let point = ray.at(t);
        let local = point - self.point;
        Some(SurfaceHit {
            t,
            point,
            outward_normal: self.normal,
            u: local.dot(self.tangent),
            v: local.dot(self.bitangent),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Sphere(Sphere),
    Quad(Quad),
    Plane(Plane),
}

impl Shape {
    pub fn hit(&self, ray: &Ray, t_min: f64, t_max: f64) -> Option<SurfaceHit> {
        match self {
            Shape::Sphere(s) => s.hit(ray, t_min, t_max),
            Shape::Quad(q) => q.hit(ray, t_min, t_max),
            Shape::Plane(p) => p.hit(ray, t_min, t_max),
        }
    }

    /// Obálka, nebo `None` pro neomezené tvary.
    pub fn bounding_box(&self) -> Option<Aabb> {
        match self {
            Shape::Sphere(s) => Some(s.bounding_box()),
            Shape::Quad(q) => Some(q.bounding_box()),
            Shape::Plane(_) => None,
        }
    }
}

/// Tvar s přiřazeným materiálem (index do tabulky materiálů scény).
#[derive(Debug, Clone, PartialEq)]
pub struct Primitive {
    pub shape: Shape,
    pub material: usize,
}

impl Primitive {
    pub fn new(shape: Shape, material: usize) -> Self {
        Primitive { shape, material }
    }

    pub fn hit(&self, ray: &Ray, t_min: f64, t_max: f64, index: usize) -> Option<HitRecord> {
        self.shape
            .hit(ray, t_min, t_max)
            .map(|h| HitRecord::new(ray, h, self.material, index))
    }
}

/// Šest quadů tvořících osově zarovnaný kvádr, normály míří ven.
pub fn box_quads(a: Point3, b: Point3) -> Vec<Quad> {
    let min = a.min(b);
    let max = a.max(b);
    let dx = Vec3::new(max.x - min.x, 0.0, 0.0);
    let dy = Vec3::new(0.0, max.y - min.y, 0.0);
    let dz = Vec3::new(0.0, 0.0, max.z - min.z);
    [
        Quad::new(Vec3::new(min.x, min.y, max.z), dx, dy), // přední (+z)
        Quad::new(Vec3::new(max.x, min.y, max.z), -dz, dy), // pravá (+x)
        Quad::new(Vec3::new(max.x, min.y, min.z), -dx, dy), // zadní (-z)
        Quad::new(Vec3::new(min.x, min.y, min.z), dz, dy), // levá (-x)
        Quad::new(Vec3::new(min.x, max.y, max.z), dx, -dz), // horní (+y)
        Quad::new(Vec3::new(min.x, min.y, min.z), dx, dz), // spodní (-y)
    ]
    .into_iter()
    .flatten()
    .collect()
}
