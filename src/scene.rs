//! Načtení a validace scény z TOML.

use crate::camera::CameraParams;
use crate::material::{Material, Texture};
use crate::render::{Background, RenderSettings, ToneMap};
use crate::shapes::{Plane, Primitive, Quad, Shape, Sphere, box_quads};
use crate::vec3::{Color, Point3, Vec3};
use crate::world::World;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

/// Připravená scéna: svět, kamera, pozadí a nastavení renderu.
#[derive(Debug, Clone)]
pub struct Scene {
    pub world: World,
    pub camera: CameraParams,
    pub background: Background,
    pub settings: RenderSettings,
}

#[derive(Debug)]
pub enum SceneError {
    Io(std::io::Error),
    /// Syntaktická chyba nebo chybný typ hodnoty (zpráva obsahuje řádek a sloupec).
    Parse(String),
    /// Hodnoty jsou syntakticky v pořádku, ale nedávají smysl.
    Invalid(String),
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SceneError::Io(e) => write!(f, "nelze přečíst scénu: {e}"),
            SceneError::Parse(e) => write!(f, "chyba v TOML: {e}"),
            SceneError::Invalid(e) => write!(f, "neplatná scéna: {e}"),
        }
    }
}

impl std::error::Error for SceneError {}

impl From<std::io::Error> for SceneError {
    fn from(e: std::io::Error) -> Self {
        SceneError::Io(e)
    }
}

fn invalid<T>(msg: impl Into<String>) -> Result<T, SceneError> {
    Err(SceneError::Invalid(msg.into()))
}

// ---------- podoba souboru ----------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneFile {
    #[serde(default)]
    render: RenderDef,
    camera: CameraDef,
    #[serde(default)]
    background: BackgroundDef,
    #[serde(default)]
    materials: BTreeMap<String, MaterialDef>,
    #[serde(default)]
    objects: Vec<ObjectDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RenderDef {
    width: u32,
    height: u32,
    samples: u32,
    max_depth: u32,
    seed: u64,
    exposure: f64,
    tonemap: ToneMap,
    sample_clamp: Option<f64>,
}

impl Default for RenderDef {
    fn default() -> Self {
        let d = RenderSettings::default();
        RenderDef {
            width: d.width,
            height: d.height,
            samples: d.samples,
            max_depth: d.max_depth,
            seed: d.seed,
            exposure: d.exposure,
            tonemap: d.tonemap,
            sample_clamp: d.sample_clamp,
        }
    }
}

fn default_vup() -> Vec3 {
    Vec3::new(0.0, 1.0, 0.0)
}

fn default_vfov() -> f64 {
    40.0
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CameraDef {
    look_from: Point3,
    look_at: Point3,
    #[serde(default = "default_vup")]
    vup: Vec3,
    #[serde(default = "default_vfov")]
    vfov: f64,
    #[serde(default)]
    aperture: f64,
    focus_dist: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum BackgroundDef {
    Solid { color: Color },
    Gradient { bottom: Color, top: Color },
}

impl Default for BackgroundDef {
    fn default() -> Self {
        BackgroundDef::Solid { color: Color::ZERO }
    }
}

/// Albedo je buď barva `[r, g, b]`, nebo šachovnice `{ even, odd, scale }`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum TextureDef {
    Solid(Color),
    Checker { even: Color, odd: Color, scale: f64 },
}

fn default_ior() -> f64 {
    1.5
}

fn default_one() -> f64 {
    1.0
}

fn default_white() -> Color {
    Color::ONE
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum MaterialDef {
    Diffuse {
        albedo: TextureDef,
    },
    Metal {
        albedo: Color,
        #[serde(default)]
        fuzz: f64,
    },
    Glass {
        #[serde(default = "default_ior")]
        ior: f64,
        #[serde(default = "default_white")]
        tint: Color,
    },
    Emissive {
        color: Color,
        #[serde(default = "default_one")]
        strength: f64,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
enum ObjectDef {
    Sphere {
        center: Point3,
        radius: f64,
        material: String,
    },
    Quad {
        corner: Point3,
        u: Vec3,
        v: Vec3,
        material: String,
    },
    #[serde(rename = "box")]
    Cuboid {
        min: Point3,
        max: Point3,
        material: String,
    },
    Plane {
        point: Point3,
        normal: Vec3,
        material: String,
    },
}

// ---------- převod a validace ----------

fn check_color(c: Color, what: &str) -> Result<(), SceneError> {
    if !c.is_finite() || c.x < 0.0 || c.y < 0.0 || c.z < 0.0 {
        return invalid(format!("{what}: barva musí mít konečné nezáporné složky"));
    }
    Ok(())
}

fn check_point(p: Vec3, what: &str) -> Result<(), SceneError> {
    if !p.is_finite() {
        return invalid(format!("{what}: souřadnice musí být konečné"));
    }
    Ok(())
}

fn build_material(name: &str, def: MaterialDef) -> Result<Material, SceneError> {
    let what = format!("materiál '{name}'");
    match def {
        MaterialDef::Diffuse { albedo } => {
            let albedo = match albedo {
                TextureDef::Solid(c) => {
                    check_color(c, &what)?;
                    Texture::Solid(c)
                }
                TextureDef::Checker { even, odd, scale } => {
                    check_color(even, &what)?;
                    check_color(odd, &what)?;
                    if !(scale > 0.0 && scale.is_finite()) {
                        return invalid(format!("{what}: scale šachovnice musí být kladné"));
                    }
                    Texture::Checker { even, odd, scale }
                }
            };
            Ok(Material::Diffuse { albedo })
        }
        MaterialDef::Metal { albedo, fuzz } => {
            check_color(albedo, &what)?;
            if !(0.0..=1.0).contains(&fuzz) {
                return invalid(format!("{what}: fuzz musí být v intervalu [0, 1]"));
            }
            Ok(Material::Metal { albedo, fuzz })
        }
        MaterialDef::Glass { ior, tint } => {
            check_color(tint, &what)?;
            if !(ior > 0.0 && ior.is_finite()) {
                return invalid(format!("{what}: index lomu musí být kladný"));
            }
            Ok(Material::Glass { ior, tint })
        }
        MaterialDef::Emissive { color, strength } => {
            check_color(color, &what)?;
            if !(strength >= 0.0 && strength.is_finite()) {
                return invalid(format!("{what}: strength musí být nezáporné"));
            }
            Ok(Material::Emissive { color, strength })
        }
    }
}

impl Scene {
    pub fn load(path: &Path) -> Result<Scene, SceneError> {
        let text = std::fs::read_to_string(path)?;
        Scene::from_toml(&text)
    }

    pub fn from_toml(text: &str) -> Result<Scene, SceneError> {
        let file: SceneFile = toml::from_str(text).map_err(|e| SceneError::Parse(e.to_string()))?;
        Scene::build(file)
    }

    fn build(file: SceneFile) -> Result<Scene, SceneError> {
        let r = file.render;
        let settings = RenderSettings {
            width: r.width,
            height: r.height,
            samples: r.samples,
            max_depth: r.max_depth,
            seed: r.seed,
            exposure: r.exposure,
            tonemap: r.tonemap,
            sample_clamp: r.sample_clamp,
        };
        validate_settings(&settings)?;

        let c = file.camera;
        check_point(c.look_from, "camera.look_from")?;
        check_point(c.look_at, "camera.look_at")?;
        let view = c.look_at - c.look_from;
        if view.near_zero() {
            return invalid("camera: look_from a look_at musí být různé body");
        }
        if view.cross(c.vup).near_zero() {
            return invalid("camera: vup nesmí být rovnoběžný se směrem pohledu");
        }
        if !(c.vfov > 0.0 && c.vfov < 180.0) {
            return invalid("camera: vfov musí být v intervalu (0, 180)");
        }
        if !(c.aperture >= 0.0 && c.aperture.is_finite()) {
            return invalid("camera: aperture musí být nezáporná");
        }
        if let Some(f) = c.focus_dist
            && !(f > 0.0 && f.is_finite())
        {
            return invalid("camera: focus_dist musí být kladná");
        }
        let camera = CameraParams {
            look_from: c.look_from,
            look_at: c.look_at,
            vup: c.vup,
            vfov: c.vfov,
            aperture: c.aperture,
            focus_dist: c.focus_dist,
        };

        let background = match file.background {
            BackgroundDef::Solid { color } => {
                check_color(color, "background")?;
                Background::Solid(color)
            }
            BackgroundDef::Gradient { bottom, top } => {
                check_color(bottom, "background")?;
                check_color(top, "background")?;
                Background::Gradient { bottom, top }
            }
        };

        let mut materials = Vec::with_capacity(file.materials.len());
        let mut material_ids = BTreeMap::new();
        for (name, def) in file.materials {
            materials.push(build_material(&name, def)?);
            material_ids.insert(name, materials.len() - 1);
        }

        let mut primitives = Vec::new();
        for (i, obj) in file.objects.into_iter().enumerate() {
            let what = format!("objekt #{}", i + 1);
            let lookup = |name: &str| {
                material_ids.get(name).copied().ok_or_else(|| {
                    SceneError::Invalid(format!("{what}: neznámý materiál '{name}'"))
                })
            };
            match obj {
                ObjectDef::Sphere {
                    center,
                    radius,
                    material,
                } => {
                    check_point(center, &what)?;
                    if !(radius > 0.0 && radius.is_finite()) {
                        return invalid(format!("{what}: poloměr koule musí být kladný"));
                    }
                    let m = lookup(material.as_str())?;
                    primitives.push(Primitive::new(
                        Shape::Sphere(Sphere::new(center, radius)),
                        m,
                    ));
                }
                ObjectDef::Quad {
                    corner,
                    u,
                    v,
                    material,
                } => {
                    check_point(corner, &what)?;
                    check_point(u, &what)?;
                    check_point(v, &what)?;
                    let m = lookup(material.as_str())?;
                    let Some(quad) = Quad::new(corner, u, v) else {
                        return invalid(format!("{what}: hrany u a v nesmí být rovnoběžné"));
                    };
                    primitives.push(Primitive::new(Shape::Quad(quad), m));
                }
                ObjectDef::Cuboid { min, max, material } => {
                    check_point(min, &what)?;
                    check_point(max, &what)?;
                    let e = max - min;
                    if e.x.abs() < 1e-9 || e.y.abs() < 1e-9 || e.z.abs() < 1e-9 {
                        return invalid(format!("{what}: kvádr musí mít nenulový objem"));
                    }
                    let m = lookup(material.as_str())?;
                    for quad in box_quads(min, max) {
                        primitives.push(Primitive::new(Shape::Quad(quad), m));
                    }
                }
                ObjectDef::Plane {
                    point,
                    normal,
                    material,
                } => {
                    check_point(point, &what)?;
                    check_point(normal, &what)?;
                    let m = lookup(material.as_str())?;
                    let Some(plane) = Plane::new(point, normal) else {
                        return invalid(format!("{what}: normála roviny nesmí být nulová"));
                    };
                    primitives.push(Primitive::new(Shape::Plane(plane), m));
                }
            }
        }

        Ok(Scene {
            world: World::new(primitives, materials),
            camera,
            background,
            settings,
        })
    }

    /// Ověří nastavení po ruční úpravě (např. přepsání z příkazové řádky).
    pub fn validate(&self) -> Result<(), SceneError> {
        validate_settings(&self.settings)
    }
}

fn validate_settings(s: &RenderSettings) -> Result<(), SceneError> {
    if s.width == 0 || s.height == 0 {
        return invalid("render: width a height musí být kladné");
    }
    if s.width > 16_384 || s.height > 16_384 {
        return invalid("render: maximální rozměr je 16384 px");
    }
    if s.samples == 0 {
        return invalid("render: samples musí být alespoň 1");
    }
    if s.max_depth == 0 {
        return invalid("render: max_depth musí být alespoň 1");
    }
    if !(s.exposure > 0.0 && s.exposure.is_finite()) {
        return invalid("render: exposure musí být kladná");
    }
    if let Some(c) = s.sample_clamp
        && !(c > 0.0 && c.is_finite())
    {
        return invalid("render: sample_clamp musí být kladný");
    }
    Ok(())
}
