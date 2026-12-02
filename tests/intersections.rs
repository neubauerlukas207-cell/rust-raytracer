//! Průsečíky paprsku s koulí, quadem a rovinou včetně okrajových případů.

use raytracer::ray::Ray;
use raytracer::shapes::{HitRecord, Plane, Quad, Sphere, box_quads};
use raytracer::vec3::Vec3;

const INF: f64 = f64::INFINITY;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn unit_sphere() -> Sphere {
    Sphere::new(Vec3::ZERO, 1.0)
}

#[test]
fn sphere_hit_from_outside_returns_near_root() {
    let ray = Ray::new(v(0.0, 0.0, -5.0), v(0.0, 0.0, 1.0));
    let hit = unit_sphere().hit(&ray, 0.0, INF).unwrap();
    assert!(close(hit.t, 4.0));
    assert_eq!(hit.point, v(0.0, 0.0, -1.0));
    assert_eq!(hit.outward_normal, v(0.0, 0.0, -1.0));
}

#[test]
fn sphere_miss() {
    let ray = Ray::new(v(0.0, 2.0, -5.0), v(0.0, 0.0, 1.0));
    assert!(unit_sphere().hit(&ray, 0.0, INF).is_none());
    // koule je za paprskem
    let behind = Ray::new(v(0.0, 0.0, 5.0), v(0.0, 0.0, 1.0));
    assert!(unit_sphere().hit(&behind, 0.0, INF).is_none());
}

#[test]
fn sphere_tangent_ray_touches_single_point() {
    let ray = Ray::new(v(0.0, 1.0, -5.0), v(0.0, 0.0, 1.0));
    let hit = unit_sphere().hit(&ray, 0.0, INF).unwrap();
    assert!(close(hit.t, 5.0));
    assert_eq!(hit.outward_normal, v(0.0, 1.0, 0.0));
    let past = Ray::new(v(0.0, 1.0 + 1e-6, -5.0), v(0.0, 0.0, 1.0));
    assert!(unit_sphere().hit(&past, 0.0, INF).is_none());
}

#[test]
fn ray_from_inside_hits_far_side_as_back_face() {
    let ray = Ray::new(Vec3::ZERO, v(1.0, 0.0, 0.0));
    let s = unit_sphere().hit(&ray, 1e-4, INF).unwrap();
    assert!(close(s.t, 1.0));
    let rec = HitRecord::new(&ray, s, 0, 0);
    assert!(!rec.front_face);
    // normála záznamu míří vždy proti paprsku
    assert_eq!(rec.normal, v(-1.0, 0.0, 0.0));
}

#[test]
fn sphere_respects_t_interval() {
    let ray = Ray::new(v(0.0, 0.0, -5.0), v(0.0, 0.0, 1.0));
    // blízký kořen (t = 4) je pod t_min → vrátí se vzdálený (t = 6)
    let far = unit_sphere().hit(&ray, 4.5, INF).unwrap();
    assert!(close(far.t, 6.0));
    assert!(unit_sphere().hit(&ray, 0.0, 3.99).is_none());
    assert!(unit_sphere().hit(&ray, 6.01, INF).is_none());
}

#[test]
fn unnormalized_direction_scales_t() {
    let ray = Ray::new(v(0.0, 0.0, -5.0), v(0.0, 0.0, 2.0));
    let hit = unit_sphere().hit(&ray, 0.0, INF).unwrap();
    assert!(close(hit.t, 2.0));
    assert_eq!(hit.point, v(0.0, 0.0, -1.0));
}

#[test]
fn sphere_normals_are_unit_and_uv_in_range() {
    let s = Sphere::new(v(1.0, 2.0, 3.0), 2.5);
    for i in 0..50 {
        let a = i as f64 * 0.37;
        let origin = v(
            1.0 + 10.0 * a.cos(),
            2.0 + 3.0 * (a * 1.7).sin(),
            3.0 + 10.0 * a.sin(),
        );
        let ray = Ray::new(origin, s.center - origin);
        let hit = s.hit(&ray, 0.0, INF).unwrap();
        assert!(close(hit.outward_normal.length(), 1.0));
        assert!(close((hit.point - s.center).length(), 2.5));
        assert!((0.0..=1.0).contains(&hit.u) && (0.0..=1.0).contains(&hit.v));
    }
}

#[test]
fn plane_hit_and_orientation() {
    let plane = Plane::new(Vec3::ZERO, v(0.0, 2.0, 0.0)).unwrap();
    assert_eq!(plane.normal(), v(0.0, 1.0, 0.0));

    let down = Ray::new(v(3.0, 4.0, -2.0), v(0.0, -1.0, 0.0));
    let hit = plane.hit(&down, 0.0, INF).unwrap();
    assert!(close(hit.t, 4.0));
    assert_eq!(hit.point, v(3.0, 0.0, -2.0));
    assert!(HitRecord::new(&down, hit, 0, 0).front_face);

    let up = Ray::new(v(0.0, -1.0, 0.0), v(1.0, 1.0, 0.0));
    let hit = plane.hit(&up, 0.0, INF).unwrap();
    assert!(close(hit.t, 1.0));
    let rec = HitRecord::new(&up, hit, 0, 0);
    assert!(!rec.front_face);
    assert_eq!(rec.normal, v(0.0, -1.0, 0.0));
}

#[test]
fn plane_parallel_and_behind_rays_miss() {
    let plane = Plane::new(Vec3::ZERO, v(0.0, 1.0, 0.0)).unwrap();
    let parallel = Ray::new(v(0.0, 1.0, 0.0), v(1.0, 0.0, 0.0));
    assert!(plane.hit(&parallel, 0.0, INF).is_none());
    // paprsek ležící přímo v rovině také nic nezasáhne
    let inside = Ray::new(Vec3::ZERO, v(0.0, 0.0, 1.0));
    assert!(plane.hit(&inside, 0.0, INF).is_none());
    let away = Ray::new(v(0.0, 1.0, 0.0), v(0.0, 1.0, 0.0));
    assert!(plane.hit(&away, 0.0, INF).is_none());
    assert!(Plane::new(Vec3::ZERO, Vec3::ZERO).is_none());
}

#[test]
fn quad_hit_reports_edge_coordinates() {
    let quad = Quad::new(v(0.0, 0.0, 0.0), v(2.0, 0.0, 0.0), v(0.0, 4.0, 0.0)).unwrap();
    assert_eq!(quad.normal(), v(0.0, 0.0, 1.0));
    let ray = Ray::new(v(0.5, 3.0, 5.0), v(0.0, 0.0, -1.0));
    let hit = quad.hit(&ray, 0.0, INF).unwrap();
    assert!(close(hit.t, 5.0));
    assert!(close(hit.u, 0.25) && close(hit.v, 0.75));
}

#[test]
fn quad_edges_are_inclusive_and_outside_misses() {
    let quad = Quad::new(Vec3::ZERO, v(1.0, 0.0, 0.0), v(0.0, 1.0, 0.0)).unwrap();
    let shoot = |x: f64, y: f64| quad.hit(&Ray::new(v(x, y, 1.0), v(0.0, 0.0, -1.0)), 0.0, INF);
    assert!(shoot(0.0, 0.0).is_some());
    assert!(shoot(1.0, 1.0).is_some());
    assert!(shoot(0.5, 1.0).is_some());
    assert!(shoot(1.001, 0.5).is_none());
    assert!(shoot(0.5, -0.001).is_none());
    // rovnoběžný paprsek
    let parallel = Ray::new(v(0.5, 0.5, 0.0), v(1.0, 0.0, 0.0));
    assert!(quad.hit(&parallel, 0.0, INF).is_none());
}

#[test]
fn skewed_quad_uses_parallelogram_coordinates() {
    // rovnoběžník se zkosenou hranou v
    let quad = Quad::new(Vec3::ZERO, v(2.0, 0.0, 0.0), v(1.0, 1.0, 0.0)).unwrap();
    let shoot = |x: f64, y: f64| quad.hit(&Ray::new(v(x, y, 1.0), v(0.0, 0.0, -1.0)), 0.0, INF);
    let hit = shoot(2.5, 0.5).unwrap(); // = 1 * u + 0.5 * v
    assert!(close(hit.u, 1.0) && close(hit.v, 0.5));
    // bod (0.2, 0.9) je v obálce, ale mimo rovnoběžník
    assert!(shoot(0.2, 0.9).is_none());
}

#[test]
fn degenerate_quad_is_rejected() {
    assert!(Quad::new(Vec3::ZERO, v(1.0, 0.0, 0.0), v(2.0, 0.0, 0.0)).is_none());
    assert!(Quad::new(Vec3::ZERO, Vec3::ZERO, v(0.0, 1.0, 0.0)).is_none());
}

#[test]
fn box_faces_point_outwards() {
    let quads = box_quads(v(-1.0, -2.0, -3.0), v(1.0, 2.0, 3.0));
    assert_eq!(quads.len(), 6);
    for q in &quads {
        let center = q.corner + (q.u + q.v) * 0.5;
        // střed stěny posunutý ve směru normály musí být vně kvádru
        assert!(center.dot(q.normal()) > 0.0, "stěna {center:?}");
    }
    // paprsek do středu zasáhne přední stěnu zvenku
    let ray = Ray::new(v(0.0, 0.0, 10.0), v(0.0, 0.0, -1.0));
    let front = quads
        .iter()
        .filter_map(|q| q.hit(&ray, 0.0, INF))
        .min_by(|a, b| a.t.total_cmp(&b.t))
        .unwrap();
    assert!(close(front.t, 7.0));
    assert!(HitRecord::new(&ray, front, 0, 0).front_face);
}
