//! Path tracer: fyzikálně založený render scén popsaných v TOML.
//!
//! Tok dat: [`scene::Scene`] načte TOML → [`world::World`] postaví BVH →
//! [`render::render`] paralelně sleduje cesty světla pro každý pixel →
//! [`render::Framebuffer`] se tónově namapuje a uloží jako PNG.

pub mod aabb;
pub mod bvh;
pub mod camera;
pub mod material;
pub mod ray;
pub mod render;
pub mod rng;
pub mod scene;
pub mod shapes;
pub mod vec3;
pub mod world;

pub use render::{Framebuffer, RenderSettings, ToneMap, render, render_with_progress};
pub use scene::{Scene, SceneError};
pub use vec3::{Color, Point3, Vec3};
