//! Property testy: BVH musí vracet přesně stejné zásahy jako průchod hrubou silou.

use proptest::prelude::*;
use raytracer::material::{Material, Texture};
use raytracer::ray::Ray;
use raytracer::shapes::{HitRecord, Plane, Primitive, Quad, Shape, Sphere};
use raytracer::vec3::Vec3;
use raytracer::world::World;

fn arb_vec(range: f64) -> impl Strategy<Value = Vec3> {
    (-range..range, -range..range, -range..range).prop_map(|(x, y, z)| Vec3::new(x, y, z))
}

fn arb_shape() -> impl Strategy<Value = Shape> {
    prop_oneof![
        6 => (arb_vec(10.0), 0.05f64..2.0)
            .prop_map(|(c, r)| Shape::Sphere(Sphere::new(c, r))),
        6 => (arb_vec(10.0), arb_vec(3.0), arb_vec(3.0))
            .prop_filter_map("degenerovaný quad", |(c, u, v)| Quad::new(c, u, v).map(Shape::Quad)),
        // osově zarovnané quady mají plochou obálku – citlivé místo pro AABB test
        2 => (arb_vec(10.0), 0.1f64..3.0, 0.1f64..3.0)
            .prop_filter_map("degenerovaný quad", |(c, a, b)| {
                Quad::new(c, Vec3::new(a, 0.0, 0.0), Vec3::new(0.0, 0.0, b)).map(Shape::Quad)
            }),
        1 => (arb_vec(10.0), arb_vec(1.0))
            .prop_filter_map("nulová normála", |(p, n)| Plane::new(p, n).map(Shape::Plane)),
    ]
}

fn world_of(shapes: Vec<Shape>) -> World {
    let primitives = shapes.into_iter().map(|s| Primitive::new(s, 0)).collect();
    let material = Material::Diffuse {
        albedo: Texture::Solid(Vec3::ONE),
    };
    World::new(primitives, vec![material])
}

fn same_hit(bvh: Option<HitRecord>, brute: Option<HitRecord>) -> Result<(), TestCaseError> {
    match (bvh, brute) {
        (None, None) => Ok(()),
        (Some(a), Some(b)) if a.primitive == b.primitive => {
            prop_assert_eq!(a, b);
            Ok(())
        }
        // dva objekty zasažené ve stejné vzdálenosti – na pořadí nezáleží
        (Some(a), Some(b)) => {
            prop_assert!((a.t - b.t).abs() <= 1e-9 * b.t.max(1.0), "{a:?} vs {b:?}");
            Ok(())
        }
        (a, b) => Err(TestCaseError::fail(format!(
            "BVH: {a:?}, hrubá síla: {b:?}"
        ))),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn bvh_matches_brute_force(
        shapes in prop::collection::vec(arb_shape(), 1..150),
        rays in prop::collection::vec((arb_vec(15.0), arb_vec(1.0)), 64),
    ) {
        let world = world_of(shapes);
        for (origin, dir) in rays {
            if dir.near_zero() {
                continue;
            }
            let ray = Ray::new(origin, dir);
            same_hit(
                world.hit(&ray, 1e-4, f64::INFINITY),
                world.hit_brute_force(&ray, 1e-4, f64::INFINITY),
            )?;
        }
    }

    #[test]
    fn bvh_respects_t_interval(
        shapes in prop::collection::vec(arb_shape(), 1..80),
        origin in arb_vec(15.0),
        dir in arb_vec(1.0),
        t_min in 0.0f64..5.0,
        span in 0.1f64..20.0,
    ) {
        prop_assume!(!dir.near_zero());
        let world = world_of(shapes);
        let ray = Ray::new(origin, dir);
        let t_max = t_min + span;
        let hit = world.hit(&ray, t_min, t_max);
        if let Some(h) = hit {
            prop_assert!(h.t > t_min && h.t < t_max);
        }
        same_hit(hit, world.hit_brute_force(&ray, t_min, t_max))?;
    }

    #[test]
    fn rays_aimed_at_spheres_always_hit(
        centers in prop::collection::vec(arb_vec(10.0), 1..100),
        pick in any::<prop::sample::Index>(),
        origin in arb_vec(30.0),
    ) {
        // paprsek mířený do středu některé koule musí něco zasáhnout
        let shapes = centers.iter().map(|&c| Shape::Sphere(Sphere::new(c, 0.5))).collect();
        let world = world_of(shapes);
        let target = centers[pick.index(centers.len())];
        prop_assume!((target - origin).length() > 0.6);
        let ray = Ray::new(origin, target - origin);
        let hit = world.hit(&ray, 1e-4, f64::INFINITY);
        prop_assert!(hit.is_some());
        prop_assert!(hit.unwrap().t <= 1.0);
    }
}
