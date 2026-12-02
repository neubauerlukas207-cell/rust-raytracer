//! Render celé scény: determinismus, zachování energie a výstup PNG.

use raytracer::render::encode_channel;
use raytracer::{Color, Scene, ToneMap, render};

/// Malá scéna se všemi materiály, hloubkou ostrosti a rovinou.
const SMALL_SCENE: &str = r#"
[render]
width = 48
height = 27
samples = 8
max_depth = 10
seed = 1234

[camera]
look_from = [0, 1.5, 6]
look_at = [0, 0.8, 0]
vfov = 35
aperture = 0.1

[background]
type = "gradient"
bottom = [1, 1, 1]
top = [0.4, 0.6, 1.0]

[materials.floor]
type = "diffuse"
albedo = { even = [0.1, 0.1, 0.1], odd = [0.9, 0.9, 0.9], scale = 1.0 }

[materials.red]
type = "diffuse"
albedo = [0.8, 0.2, 0.1]

[materials.gold]
type = "metal"
albedo = [0.9, 0.7, 0.3]
fuzz = 0.1

[materials.glass]
type = "glass"
ior = 1.5

[materials.lamp]
type = "emissive"
color = [1, 0.8, 0.6]
strength = 5

[[objects]]
type = "plane"
point = [0, 0, 0]
normal = [0, 1, 0]
material = "floor"

[[objects]]
type = "sphere"
center = [-1.5, 0.7, 0]
radius = 0.7
material = "red"

[[objects]]
type = "sphere"
center = [0, 0.8, 0]
radius = 0.8
material = "glass"

[[objects]]
type = "box"
min = [1, 0, -0.5]
max = [2, 1.2, 0.5]
material = "gold"

[[objects]]
type = "quad"
corner = [-1, 3, -1]
u = [2, 0, 0]
v = [0, 0, 2]
material = "lamp"
"#;

fn furnace_scene(material: &str, size: u32, samples: u32, max_depth: u32) -> Scene {
    let text = format!(
        r#"
        [render]
        width = {size}
        height = {size}
        samples = {samples}
        max_depth = {max_depth}

        [camera]
        look_from = [0, 0, 5]
        look_at = [0, 0, 0]
        vfov = 30

        [background]
        type = "solid"
        color = [1, 1, 1]

        [materials.m]
        {material}

        [[objects]]
        type = "sphere"
        center = [0, 0, 0]
        radius = 1
        material = "m"
        "#
    );
    Scene::from_toml(&text).unwrap()
}

#[test]
fn render_is_deterministic_for_fixed_seed() {
    let scene = Scene::from_toml(SMALL_SCENE).unwrap();
    let a = render(&scene);
    let b = render(&scene);
    assert_eq!(a, b);
    assert_eq!((a.width, a.height), (48, 27));
    assert!(a.pixels.iter().all(|c| c.is_finite()));
}

#[test]
fn render_does_not_depend_on_thread_count() {
    let scene = Scene::from_toml(SMALL_SCENE).unwrap();
    let pool = |n| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap()
    };
    let single = pool(1).install(|| render(&scene));
    let multi = pool(4).install(|| render(&scene));
    assert_eq!(single, multi);
}

#[test]
fn bvh_and_brute_force_render_identical_images() {
    let mut scene = Scene::from_toml(SMALL_SCENE).unwrap();
    let with_bvh = render(&scene);
    scene.world.set_use_bvh(false);
    assert_eq!(with_bvh, render(&scene));
}

#[test]
fn different_seed_gives_different_noise_but_similar_image() {
    let mut scene = Scene::from_toml(SMALL_SCENE).unwrap();
    let a = render(&scene);
    scene.settings.seed = 4321;
    let b = render(&scene);
    assert_ne!(a, b);
    // šum je jiný, ale průměrný jas obrazu se liší jen málo
    let (la, lb) = (a.average().luminance(), b.average().luminance());
    assert!((la - lb).abs() / la < 0.05, "{la} vs {lb}");
}

#[test]
fn white_furnace_diffuse_sphere_reflects_its_albedo() {
    // V rovnoměrném bílém prostředí odráží konvexní lambertovské těleso
    // přesně svoje albedo – každá cesta: jeden odraz a pak únik do pozadí.
    let scene = furnace_scene(
        "type = \"diffuse\"\nalbedo = [0.5, 0.5, 0.5]",
        33,
        16,
        8,
    );
    let img = render(&scene);
    assert_eq!(img.get(16, 16), Color::splat(0.5));
    assert_eq!(img.get(0, 0), Color::ONE);
    assert_eq!(img.get(32, 32), Color::ONE);
    for c in &img.pixels {
        assert!(c.x >= 0.5 - 1e-12 && c.x <= 1.0 + 1e-12, "{c:?}");
        assert_eq!(c.x, c.y);
        assert_eq!(c.y, c.z);
    }
}

#[test]
fn white_furnace_clear_glass_conserves_energy() {
    // čiré sklo nic nepohlcuje: světlo se jen odráží a láme, takže koule
    // v bílém prostředí musí zmizet (všechny pixely ≈ 1)
    let scene = furnace_scene("type = \"glass\"\nior = 1.5", 24, 64, 64);
    let img = render(&scene);
    assert_eq!(img.get(12, 12), Color::ONE);
    for c in &img.pixels {
        assert!(c.max_component() <= 1.0 + 1e-12, "{c:?}");
    }
    let avg = img.average().x;
    assert!(avg > 0.995, "průměr {avg}");
}

#[test]
fn emissive_quad_seen_directly_has_exact_radiance() {
    let scene = Scene::from_toml(
        r#"
        [render]
        width = 8
        height = 8
        samples = 4

        [camera]
        look_from = [0, 0, 1]
        look_at = [0, 0, 0]
        vfov = 60

        [materials.light]
        type = "emissive"
        color = [1, 0.5, 0.25]
        strength = 3

        [[objects]]
        type = "quad"
        corner = [-10, -10, 0]
        u = [20, 0, 0]
        v = [0, 20, 0]
        material = "light"
        "#,
    )
    .unwrap();
    let img = render(&scene);
    assert!(img.pixels.iter().all(|&c| c == Color::new(3.0, 1.5, 0.75)));
}

#[test]
fn png_output_has_expected_size_and_pixels() {
    let mut scene = furnace_scene("type = \"emissive\"\ncolor = [0.75, 0.75, 0.75]", 10, 1, 4);
    scene.settings.width = 20;
    let img = render(&scene);
    let path = std::env::temp_dir().join(format!("raytracer-test-{}.png", std::process::id()));
    img.save_png(&path, 1.0, ToneMap::Clamp).unwrap();
    let decoded = image::open(&path).unwrap().to_rgb8();
    std::fs::remove_file(&path).unwrap();

    assert_eq!(decoded.dimensions(), (20, 10));
    // střed je svítící koule, roh bílé pozadí
    let center = encode_channel(0.75, ToneMap::Clamp);
    assert_eq!(decoded.get_pixel(10, 5).0, [center; 3]);
    assert_eq!(decoded.get_pixel(0, 0).0, [255; 3]);
}

#[test]
fn bundled_scenes_are_valid() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes");
    let mut count = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "toml") {
            let scene = Scene::load(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert!(!scene.world.primitives.is_empty());
            count += 1;
        }
    }
    assert!(count >= 2);
}
