//! Načítání scén z TOML: výchozí hodnoty, převod objektů a chybová hlášení.

use raytracer::material::{Material, Texture};
use raytracer::render::Background;
use raytracer::shapes::Shape;
use raytracer::{Scene, SceneError, ToneMap, Vec3};

const CAMERA: &str = "[camera]\nlook_from = [0, 1, 5]\nlook_at = [0, 1, 0]\n";

fn parse(body: &str) -> Result<Scene, SceneError> {
    Scene::from_toml(&format!("{CAMERA}\n{body}"))
}

fn invalid_message(body: &str) -> String {
    match parse(body) {
        Err(SceneError::Invalid(msg)) => msg,
        other => panic!("čekána chyba validace, přišlo {other:?}"),
    }
}

fn parse_message(body: &str) -> String {
    match parse(body) {
        Err(SceneError::Parse(msg)) => msg,
        other => panic!("čekána chyba parsování, přišlo {other:?}"),
    }
}

#[test]
fn minimal_scene_uses_defaults() {
    let scene = parse("").unwrap();
    assert_eq!(scene.settings.width, 400);
    assert_eq!(scene.settings.height, 225);
    assert_eq!(scene.settings.tonemap, ToneMap::Clamp);
    assert_eq!(scene.camera.vup, Vec3::new(0.0, 1.0, 0.0));
    assert_eq!(scene.camera.vfov, 40.0);
    assert_eq!(scene.camera.aperture, 0.0);
    assert_eq!(scene.background, Background::Solid(Vec3::ZERO));
    assert!(scene.world.primitives.is_empty());
}

#[test]
fn all_object_and_material_kinds_are_converted() {
    let scene = parse(
        r#"
        [render]
        width = 64
        height = 32
        tonemap = "aces"
        sample_clamp = 10

        [background]
        type = "gradient"
        bottom = [1, 1, 1]
        top = [0, 0, 1]

        [materials.check]
        type = "diffuse"
        albedo = { even = [0, 0, 0], odd = [1, 1, 1], scale = 0.5 }

        [materials.steel]
        type = "metal"
        albedo = [0.8, 0.8, 0.8]

        [materials.water]
        type = "glass"
        ior = 1.33

        [materials.sun]
        type = "emissive"
        color = [1, 1, 1]

        [[objects]]
        type = "plane"
        point = [0, 0, 0]
        normal = [0, 1, 0]
        material = "check"

        [[objects]]
        type = "box"
        min = [0, 0, 0]
        max = [1, 2, 3]
        material = "steel"

        [[objects]]
        type = "sphere"
        center = [0, 1, 0]
        radius = 1
        material = "water"

        [[objects]]
        type = "quad"
        corner = [0, 5, 0]
        u = [1, 0, 0]
        v = [0, 0, 1]
        material = "sun"
        "#,
    )
    .unwrap();

    assert_eq!(scene.settings.tonemap, ToneMap::Aces);
    assert_eq!(scene.settings.sample_clamp, Some(10.0));
    // rovina + 6 stěn kvádru + koule + quad
    let prims = &scene.world.primitives;
    assert_eq!(prims.len(), 9);
    assert!(matches!(prims[0].shape, Shape::Plane(_)));
    assert!(
        prims[1..7]
            .iter()
            .all(|p| matches!(p.shape, Shape::Quad(_)))
    );
    assert!(matches!(prims[7].shape, Shape::Sphere(_)));

    let material_of = |i: usize| &scene.world.materials[prims[i].material];
    assert!(matches!(
        material_of(0),
        Material::Diffuse {
            albedo: Texture::Checker { .. }
        }
    ));
    assert_eq!(
        *material_of(1),
        Material::Metal {
            albedo: Vec3::splat(0.8),
            fuzz: 0.0
        }
    );
    assert_eq!(
        *material_of(7),
        Material::Glass {
            ior: 1.33,
            tint: Vec3::ONE
        }
    );
    assert_eq!(material_of(8).emitted(), Vec3::ONE);
}

#[test]
fn unknown_material_is_reported_with_object_number() {
    let msg = invalid_message(
        r#"
        [[objects]]
        type = "sphere"
        center = [0, 0, 0]
        radius = 1
        material = "chrome"
        "#,
    );
    assert!(msg.contains("objekt #1"), "{msg}");
    assert!(msg.contains("chrome"), "{msg}");
}

#[test]
fn typo_in_field_name_is_rejected() {
    let msg = parse_message(
        r#"
        [materials.m]
        type = "diffuse"
        albedo = [1, 1, 1]

        [[objects]]
        type = "sphere"
        center = [0, 0, 0]
        radus = 1
        material = "m"
        "#,
    );
    assert!(msg.contains("radus"), "{msg}");
}

#[test]
fn unknown_object_type_and_wrong_value_type_are_parse_errors() {
    let msg = parse_message("[[objects]]\ntype = \"torus\"\n");
    assert!(msg.contains("torus"), "{msg}");
    parse_message("[render]\nwidth = \"wide\"\n");
    parse_message("[materials.m]\ntype = \"diffuse\"\nalbedo = [1, 1]\n");
    // chybějící kamera
    assert!(matches!(
        Scene::from_toml("[render]\nwidth = 10\n"),
        Err(SceneError::Parse(_))
    ));
}

#[test]
fn physically_invalid_values_are_rejected() {
    let m = "[materials.m]\ntype = \"diffuse\"\nalbedo = [1, 1, 1]\n";
    let cases = [
        "[render]\nwidth = 0\n".to_string(),
        "[render]\nsamples = 0\n".to_string(),
        "[render]\nexposure = -1\n".to_string(),
        "[materials.x]\ntype = \"metal\"\nalbedo = [1, 1, 1]\nfuzz = 1.5\n".to_string(),
        "[materials.x]\ntype = \"glass\"\nior = 0\n".to_string(),
        "[materials.x]\ntype = \"diffuse\"\nalbedo = [-1, 0, 0]\n".to_string(),
        "[materials.x]\ntype = \"emissive\"\ncolor = [1, 1, 1]\nstrength = -2\n".to_string(),
        format!(
            "{m}[[objects]]\ntype = \"sphere\"\ncenter = [0, 0, 0]\nradius = -1\nmaterial = \"m\"\n"
        ),
        format!(
            "{m}[[objects]]\ntype = \"quad\"\ncorner = [0, 0, 0]\nu = [1, 0, 0]\nv = [2, 0, 0]\nmaterial = \"m\"\n"
        ),
        format!(
            "{m}[[objects]]\ntype = \"plane\"\npoint = [0, 0, 0]\nnormal = [0, 0, 0]\nmaterial = \"m\"\n"
        ),
        format!(
            "{m}[[objects]]\ntype = \"box\"\nmin = [0, 0, 0]\nmax = [1, 0, 1]\nmaterial = \"m\"\n"
        ),
    ];
    for body in &cases {
        invalid_message(body);
    }
}

#[test]
fn degenerate_camera_is_rejected() {
    let same_point = "[camera]\nlook_from = [1, 1, 1]\nlook_at = [1, 1, 1]\n";
    let vertical = "[camera]\nlook_from = [0, 5, 0]\nlook_at = [0, 0, 0]\n";
    let fov = "[camera]\nlook_from = [0, 0, 5]\nlook_at = [0, 0, 0]\nvfov = 180\n";
    for text in [same_point, vertical, fov] {
        assert!(
            matches!(Scene::from_toml(text), Err(SceneError::Invalid(_))),
            "{text}"
        );
    }
    // svislý pohled jde, když se změní vup
    let ok = "[camera]\nlook_from = [0, 5, 0]\nlook_at = [0, 0, 0]\nvup = [0, 0, -1]\n";
    assert!(Scene::from_toml(ok).is_ok());
}

#[test]
fn missing_file_is_io_error() {
    let err = Scene::load(std::path::Path::new("neexistuje.toml")).unwrap_err();
    assert!(matches!(err, SceneError::Io(_)));
    assert!(err.to_string().contains("nelze přečíst"));
}
