//! Odraz, lom, Fresnel a statistické chování materiálů.

use proptest::prelude::*;
use raytracer::material::{Material, Texture, fresnel_dielectric, reflect, refract, schlick};
use raytracer::ray::Ray;
use raytracer::rng::Rng;
use raytracer::shapes::HitRecord;
use raytracer::vec3::Vec3;

const GLASS: f64 = 1.5;

fn v(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// Jednotkový směr dopadající pod úhlem `theta` od normály (0, 1, 0).
fn incoming(theta: f64) -> Vec3 {
    v(theta.sin(), -theta.cos(), 0.0)
}

fn sin_from_normal(d: Vec3, n: Vec3) -> f64 {
    d.normalized().cross(n).length()
}

/// Zásah vodorovné plochy v počátku zvenku (nebo zevnitř tělesa).
fn hit_record(front_face: bool) -> HitRecord {
    HitRecord {
        t: 1.0,
        point: Vec3::ZERO,
        normal: v(0.0, 1.0, 0.0),
        front_face,
        u: 0.0,
        v: 0.0,
        material: 0,
        primitive: 0,
    }
}

#[test]
fn reflect_mirrors_across_normal() {
    let n = v(0.0, 1.0, 0.0);
    assert_eq!(reflect(v(1.0, -1.0, 0.0), n), v(1.0, 1.0, 0.0));
    assert_eq!(reflect(v(0.0, -1.0, 0.0), n), v(0.0, 1.0, 0.0));
    // tečný směr se nemění
    assert_eq!(reflect(v(1.0, 0.0, 0.0), n), v(1.0, 0.0, 0.0));
}

#[test]
fn normal_incidence_passes_straight_through() {
    let n = v(0.0, 1.0, 0.0);
    let r = refract(v(0.0, -1.0, 0.0), n, 1.0 / GLASS).unwrap();
    assert!((r - v(0.0, -1.0, 0.0)).length() < 1e-12);
}

#[test]
fn total_internal_reflection_beyond_critical_angle() {
    let n = v(0.0, 1.0, 0.0);
    let critical = (1.0 / GLASS).asin();
    // zevnitř skla ven: eta = 1.5
    assert!(refract(incoming(critical - 0.01), n, GLASS).is_some());
    assert!(refract(incoming(critical + 0.01), n, GLASS).is_none());
    assert_eq!(fresnel_dielectric((critical + 0.01).cos(), GLASS), 1.0);
    // ze vzduchu do skla k totálnímu odrazu nedojde nikdy
    assert!(refract(incoming(1.55), n, 1.0 / GLASS).is_some());
}

#[test]
fn fresnel_known_values() {
    // kolmý dopad: ((n1 - n2) / (n1 + n2))² = 0.04 pro sklo
    assert!((fresnel_dielectric(1.0, 1.0 / GLASS) - 0.04).abs() < 1e-12);
    assert!((fresnel_dielectric(1.0, GLASS) - 0.04).abs() < 1e-12);
    // klouzavý dopad odráží vše
    assert!((fresnel_dielectric(0.0, 1.0 / GLASS) - 1.0).abs() < 1e-12);
    // stejné prostředí na obou stranách nic neodráží
    assert!(fresnel_dielectric(0.3, 1.0).abs() < 1e-12);
    // Brewsterův úhel: p-polarizace se neodráží, zbývá polovina s-složky
    let brewster = GLASS.atan();
    let cos_i = brewster.cos();
    let cos_t = (1.0 - (brewster.sin() / GLASS).powi(2)).sqrt();
    let rs = ((cos_i - GLASS * cos_t) / (cos_i + GLASS * cos_t)).powi(2);
    assert!((fresnel_dielectric(cos_i, 1.0 / GLASS) - rs / 2.0).abs() < 1e-12);
}

#[test]
fn schlick_approximates_exact_fresnel() {
    for i in 0..=89 {
        let theta = (i as f64).to_radians();
        let exact = fresnel_dielectric(theta.cos(), 1.0 / GLASS);
        let approx = schlick(theta.cos(), 1.0 / GLASS);
        assert!(
            (exact - approx).abs() < 0.04,
            "úhel {i}°: {exact} vs {approx}"
        );
    }
}

proptest! {
    #[test]
    fn reflection_preserves_length_and_angle(
        theta in 0.0f64..1.57,
        phi in 0.0f64..std::f64::consts::TAU,
    ) {
        let n = v(0.0, 1.0, 0.0);
        let d = v(theta.sin() * phi.cos(), -theta.cos(), theta.sin() * phi.sin());
        let r = reflect(d, n);
        prop_assert!((r.length() - 1.0).abs() < 1e-12);
        // úhel odrazu = úhel dopadu
        prop_assert!((r.dot(n) - (-d.dot(n))).abs() < 1e-12);
        // dvojí odraz vrací původní směr
        prop_assert!((reflect(r, n) - d).length() < 1e-12);
        // odražený paprsek leží v rovině dopadu
        prop_assert!(d.cross(n).dot(r).abs() < 1e-12);
    }

    #[test]
    fn refraction_obeys_snells_law(theta in 0.0f64..1.55, ior in 1.0f64..2.5) {
        let n = v(0.0, 1.0, 0.0);
        let d = incoming(theta);
        let eta = 1.0 / ior;
        let t = refract(d, n, eta).unwrap();
        prop_assert!((t.length() - 1.0).abs() < 1e-9);
        // n1 sin θ1 = n2 sin θ2
        prop_assert!((sin_from_normal(d, n) - ior * sin_from_normal(t, n)).abs() < 1e-9);
        // lomený paprsek pokračuje pod povrch a ve stejné rovině
        prop_assert!(t.y < 0.0);
        prop_assert!(t.z.abs() < 1e-12);
    }

    #[test]
    fn fresnel_is_reciprocal(theta in 0.0f64..1.5, ior in 1.05f64..2.5) {
        // odrazivost je stejná pro průchod sklo → vzduch po lomené dráze
        let cos_i = theta.cos();
        let sin_t = theta.sin() / ior;
        let cos_t = (1.0 - sin_t * sin_t).sqrt();
        let outside = fresnel_dielectric(cos_i, 1.0 / ior);
        let inside = fresnel_dielectric(cos_t, ior);
        prop_assert!((outside - inside).abs() < 1e-9);
        prop_assert!((0.0..=1.0).contains(&outside));
    }
}

#[test]
fn glass_reflects_four_percent_at_normal_incidence() {
    let glass = Material::Glass {
        ior: GLASS,
        tint: Vec3::ONE,
    };
    let ray = Ray::new(v(0.0, 1.0, 0.0), v(0.0, -1.0, 0.0));
    let mut rng = Rng::new(11);
    let n = 200_000;
    let mut reflected = 0;
    for _ in 0..n {
        let s = glass.scatter(&ray, &hit_record(true), &mut rng).unwrap();
        assert_eq!(s.attenuation, Vec3::ONE);
        if s.ray.dir.y > 0.0 {
            reflected += 1;
        }
    }
    let fraction = reflected as f64 / n as f64;
    assert!((fraction - 0.04).abs() < 0.003, "odraženo {fraction}");
}

#[test]
fn glass_beyond_critical_angle_always_reflects_inside() {
    let glass = Material::Glass {
        ior: GLASS,
        tint: Vec3::ONE,
    };
    // paprsek uvnitř skla (back face) pod úhlem 60° > kritický úhel 41.8°
    let ray = Ray::new(Vec3::ZERO, incoming(60f64.to_radians()));
    let mut rng = Rng::new(5);
    for _ in 0..1000 {
        let s = glass.scatter(&ray, &hit_record(false), &mut rng).unwrap();
        assert!(s.ray.dir.y > 0.0);
    }
}

#[test]
fn diffuse_scatter_is_cosine_weighted() {
    let diffuse = Material::Diffuse {
        albedo: Texture::Solid(v(0.2, 0.4, 0.6)),
    };
    let ray = Ray::new(v(0.0, 1.0, 0.0), v(0.3, -1.0, 0.1));
    let mut rng = Rng::new(2);
    let n = 100_000;
    let mut sum_cos = 0.0;
    for _ in 0..n {
        let s = diffuse.scatter(&ray, &hit_record(true), &mut rng).unwrap();
        assert_eq!(s.attenuation, v(0.2, 0.4, 0.6));
        let cos = s.ray.dir.normalized().y;
        assert!(cos >= 0.0);
        sum_cos += cos;
    }
    // pro kosinové rozložení na polokouli je E[cos θ] = 2/3
    let mean = sum_cos / n as f64;
    assert!((mean - 2.0 / 3.0).abs() < 0.005, "E[cos] = {mean}");
}

#[test]
fn polished_metal_is_a_perfect_mirror() {
    let metal = Material::Metal {
        albedo: v(0.9, 0.8, 0.5),
        fuzz: 0.0,
    };
    let ray = Ray::new(v(-1.0, 1.0, 0.0), v(1.0, -1.0, 0.0));
    let s = metal
        .scatter(&ray, &hit_record(true), &mut Rng::new(0))
        .unwrap();
    assert!((s.ray.dir - v(1.0, 1.0, 0.0).normalized()).length() < 1e-12);
    assert_eq!(s.attenuation, v(0.9, 0.8, 0.5));
}

#[test]
fn fuzzy_metal_never_scatters_below_surface() {
    let metal = Material::Metal {
        albedo: Vec3::ONE,
        fuzz: 1.0,
    };
    // téměř klouzavý dopad – část rozmazaných odrazů by mířila pod povrch
    let ray = Ray::new(v(-1.0, 0.05, 0.0), v(1.0, -0.05, 0.0));
    let mut rng = Rng::new(4);
    let mut absorbed = 0;
    for _ in 0..10_000 {
        match metal.scatter(&ray, &hit_record(true), &mut rng) {
            Some(s) => assert!(s.ray.dir.y > 0.0),
            None => absorbed += 1,
        }
    }
    assert!(absorbed > 1000, "pohlceno jen {absorbed}");
}

#[test]
fn light_emits_and_does_not_scatter() {
    let light = Material::Emissive {
        color: v(1.0, 0.5, 0.25),
        strength: 4.0,
    };
    assert_eq!(light.emitted(), v(4.0, 2.0, 1.0));
    let ray = Ray::new(v(0.0, 1.0, 0.0), v(0.0, -1.0, 0.0));
    assert!(
        light
            .scatter(&ray, &hit_record(true), &mut Rng::new(0))
            .is_none()
    );
    let diffuse = Material::Diffuse {
        albedo: Texture::Solid(Vec3::ONE),
    };
    assert_eq!(diffuse.emitted(), Vec3::ZERO);
}

#[test]
fn checker_texture_alternates() {
    let t = Texture::Checker {
        even: Vec3::ZERO,
        odd: Vec3::ONE,
        scale: 0.5,
    };
    assert_eq!(t.value(0.1, 0.1), Vec3::ZERO);
    assert_eq!(t.value(0.6, 0.1), Vec3::ONE);
    assert_eq!(t.value(0.6, 0.6), Vec3::ZERO);
    // záporné souřadnice pokračují ve stejném vzoru (žádný dvojitý pruh kolem nuly)
    assert_eq!(t.value(-0.1, 0.1), Vec3::ONE);
    assert_eq!(t.value(-0.1, -0.1), Vec3::ZERO);
}
