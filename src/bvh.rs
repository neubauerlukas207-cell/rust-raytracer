//! Hierarchie obálek (BVH) stavěná podle SAH (surface area heuristic).
//!
//! Uzly jsou v jednom plochém poli, listy odkazují na souvislý úsek pole
//! `indices`. Průchod je iterativní se zásobníkem na zásobníku vlákna
//! a nejdřív navštěvuje bližší potomek, aby se `t_max` rychle zmenšovalo.

use crate::aabb::Aabb;
use crate::ray::Ray;
use crate::shapes::{HitRecord, Primitive};
use crate::vec3::Point3;

const BUCKETS: usize = 12;
/// Maximální počet primitiv v listu, kdy se ještě nedělí (pokud se to podle SAH nevyplatí).
const MAX_LEAF: usize = 4;
/// Od této hloubky se dělí napůl podle počtu, takže hloubka stromu je omezená.
const SAH_DEPTH_LIMIT: usize = 32;
const STACK_SIZE: usize = 96;
/// Relativní cena průchodu uzlem vůči testu průsečíku s primitivem.
const TRAVERSAL_COST: f64 = 0.125;

#[derive(Debug, Clone, Copy)]
enum NodeKind {
    Leaf { start: usize, count: usize },
    Interior { left: usize, right: usize },
}

#[derive(Debug, Clone, Copy)]
struct Node {
    bbox: Aabb,
    kind: NodeKind,
}

#[derive(Debug, Clone, Copy)]
struct BuildItem {
    index: usize,
    bbox: Aabb,
    centroid: Point3,
}

#[derive(Debug, Clone, Default)]
pub struct Bvh {
    nodes: Vec<Node>,
    indices: Vec<usize>,
    depth: usize,
}

impl Bvh {
    /// Postaví BVH nad všemi primitivy, která mají obálku.
    /// Neomezená primitiva (roviny) se přeskočí.
    pub fn build(primitives: &[Primitive]) -> Bvh {
        let mut items: Vec<BuildItem> = primitives
            .iter()
            .enumerate()
            .filter_map(|(index, p)| {
                p.shape.bounding_box().map(|bbox| BuildItem {
                    index,
                    bbox,
                    centroid: bbox.centroid(),
                })
            })
            .collect();
        let mut bvh = Bvh {
            nodes: Vec::with_capacity(items.len() * 2),
            indices: Vec::with_capacity(items.len()),
            depth: 0,
        };
        if !items.is_empty() {
            bvh.build_node(&mut items, 1);
        }
        bvh
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    pub fn primitive_count(&self) -> usize {
        self.indices.len()
    }

    pub fn depth(&self) -> usize {
        self.depth
    }

    fn build_node(&mut self, items: &mut [BuildItem], depth: usize) -> usize {
        self.depth = self.depth.max(depth);
        let bbox = items.iter().fold(Aabb::EMPTY, |b, it| b.union(&it.bbox));
        let node_index = self.nodes.len();
        self.nodes.push(Node {
            bbox,
            kind: NodeKind::Leaf { start: 0, count: 0 },
        });

        let mid = if items.len() <= 1 {
            None
        } else if depth >= SAH_DEPTH_LIMIT {
            Some(median_split(items, &bbox))
        } else {
            sah_split(items, &bbox)
        };

        match mid {
            Some(mid) => {
                let (left_items, right_items) = items.split_at_mut(mid);
                let left = self.build_node(left_items, depth + 1);
                let right = self.build_node(right_items, depth + 1);
                self.nodes[node_index].kind = NodeKind::Interior { left, right };
            }
            None => {
                let start = self.indices.len();
                self.indices.extend(items.iter().map(|it| it.index));
                self.nodes[node_index].kind = NodeKind::Leaf {
                    start,
                    count: items.len(),
                };
            }
        }
        node_index
    }

    /// Nejbližší zásah v intervalu `(t_min, t_max)`.
    pub fn hit(
        &self,
        primitives: &[Primitive],
        ray: &Ray,
        t_min: f64,
        mut t_max: f64,
    ) -> Option<HitRecord> {
        let root = self.nodes.first()?;
        let inv_dir = ray.dir.recip();
        let entry = root.bbox.hit_distance(ray, inv_dir, t_min, t_max)?;

        let mut stack = [(0usize, 0.0f64); STACK_SIZE];
        stack[0] = (0, entry);
        let mut sp = 1;
        let mut closest = None;

        while sp > 0 {
            sp -= 1;
            let (index, entry) = stack[sp];
            // mezitím jsme mohli najít bližší zásah
            if entry > t_max {
                continue;
            }
            match self.nodes[index].kind {
                NodeKind::Leaf { start, count } => {
                    for &pi in &self.indices[start..start + count] {
                        if let Some(hit) = primitives[pi].hit(ray, t_min, t_max, pi) {
                            t_max = hit.t;
                            closest = Some(hit);
                        }
                    }
                }
                NodeKind::Interior { left, right } => {
                    let hl = self.nodes[left]
                        .bbox
                        .hit_distance(ray, inv_dir, t_min, t_max);
                    let hr = self.nodes[right]
                        .bbox
                        .hit_distance(ray, inv_dir, t_min, t_max);
                    match (hl, hr) {
                        (Some(tl), Some(tr)) => {
                            // vzdálenější dolů, bližší navrch – zpracuje se první
                            let (near, far) = if tl <= tr {
                                ((left, tl), (right, tr))
                            } else {
                                ((right, tr), (left, tl))
                            };
                            stack[sp] = far;
                            stack[sp + 1] = near;
                            sp += 2;
                        }
                        (Some(tl), None) => {
                            stack[sp] = (left, tl);
                            sp += 1;
                        }
                        (None, Some(tr)) => {
                            stack[sp] = (right, tr);
                            sp += 1;
                        }
                        (None, None) => {}
                    }
                }
            }
        }
        closest
    }
}

/// Rozdělí položky napůl podle těžiště na nejdelší ose obálky.
fn median_split(items: &mut [BuildItem], bbox: &Aabb) -> usize {
    let e = bbox.extent();
    let axis = if e.x >= e.y && e.x >= e.z {
        0
    } else if e.y >= e.z {
        1
    } else {
        2
    };
    let mid = items.len() / 2;
    items.select_nth_unstable_by(mid, |a, b| a.centroid[axis].total_cmp(&b.centroid[axis]));
    mid
}

fn bucket_index(c: f64, lo: f64, extent: f64) -> usize {
    (((c - lo) / extent * BUCKETS as f64) as usize).min(BUCKETS - 1)
}

#[derive(Debug, Clone, Copy)]
struct Bucket {
    count: usize,
    bbox: Aabb,
}

/// Najde nejlevnější dělení podle SAH (přihrádky podél každé osy) a položky
/// podle něj přeskládá. Vrací index dělení, nebo `None`, když je levnější list.
fn sah_split(items: &mut [BuildItem], bbox: &Aabb) -> Option<usize> {
    let centroids = items.iter().fold(Aabb::EMPTY, |b, it| b.grow(it.centroid));
    let parent_area = bbox.surface_area();
    let n = items.len();

    let mut best: Option<(f64, usize, usize)> = None; // (cena, osa, přihrádka)
    for axis in 0..3 {
        let lo = centroids.min[axis];
        let extent = centroids.max[axis] - lo;
        if extent <= 0.0 {
            continue;
        }
        let mut buckets = [Bucket {
            count: 0,
            bbox: Aabb::EMPTY,
        }; BUCKETS];
        for it in items.iter() {
            let b = &mut buckets[bucket_index(it.centroid[axis], lo, extent)];
            b.count += 1;
            b.bbox = b.bbox.union(&it.bbox);
        }

        // ceny zprava doleva předpočítané, aby bylo vyhodnocení lineární
        let mut right_area = [0.0; BUCKETS];
        let mut right_count = [0usize; BUCKETS];
        let mut acc = Bucket {
            count: 0,
            bbox: Aabb::EMPTY,
        };
        for i in (1..BUCKETS).rev() {
            acc.count += buckets[i].count;
            acc.bbox = acc.bbox.union(&buckets[i].bbox);
            right_area[i] = acc.bbox.surface_area();
            right_count[i] = acc.count;
        }

        let mut left = Bucket {
            count: 0,
            bbox: Aabb::EMPTY,
        };
        for split in 1..BUCKETS {
            left.count += buckets[split - 1].count;
            left.bbox = left.bbox.union(&buckets[split - 1].bbox);
            if left.count == 0 || right_count[split] == 0 {
                continue;
            }
            let cost = TRAVERSAL_COST
                + (left.count as f64 * left.bbox.surface_area()
                    + right_count[split] as f64 * right_area[split])
                    / parent_area.max(f64::MIN_POSITIVE);
            if best.is_none_or(|(c, _, _)| cost < c) {
                best = Some((cost, axis, split));
            }
        }
    }

    match best {
        Some((cost, axis, split)) if cost < n as f64 || n > MAX_LEAF => {
            let lo = centroids.min[axis];
            let extent = centroids.max[axis] - lo;
            let mut mid = 0;
            for i in 0..n {
                if bucket_index(items[i].centroid[axis], lo, extent) < split {
                    items.swap(i, mid);
                    mid += 1;
                }
            }
            Some(mid)
        }
        Some(_) => None,
        // všechna těžiště v jednom bodě – SAH nemá podle čeho dělit
        None if n > MAX_LEAF => Some(median_split(items, bbox)),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes::{Shape, Sphere};
    use crate::vec3::Vec3;

    fn spheres(n: usize) -> Vec<Primitive> {
        (0..n)
            .map(|i| {
                let x = (i % 10) as f64 * 3.0;
                let z = (i / 10) as f64 * 3.0;
                Primitive::new(Shape::Sphere(Sphere::new(Vec3::new(x, 0.0, z), 1.0)), 0)
            })
            .collect()
    }

    #[test]
    fn empty_bvh_never_hits() {
        let bvh = Bvh::build(&[]);
        let ray = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, 1.0));
        assert!(bvh.hit(&[], &ray, 0.0, f64::INFINITY).is_none());
        assert_eq!(bvh.node_count(), 0);
    }

    #[test]
    fn every_primitive_is_in_exactly_one_leaf() {
        let prims = spheres(100);
        let bvh = Bvh::build(&prims);
        let mut seen = bvh.indices.clone();
        seen.sort_unstable();
        assert_eq!(seen, (0..100).collect::<Vec<_>>());
        assert!(bvh.depth() < 20, "hloubka {}", bvh.depth());
    }

    #[test]
    fn children_are_inside_parent_bounds() {
        let prims = spheres(57);
        let bvh = Bvh::build(&prims);
        for node in &bvh.nodes {
            match node.kind {
                NodeKind::Interior { left, right } => {
                    for child in [left, right] {
                        let c = bvh.nodes[child].bbox;
                        assert_eq!(node.bbox.union(&c), node.bbox);
                    }
                }
                NodeKind::Leaf { start, count } => {
                    assert!(count > 0);
                    for &pi in &bvh.indices[start..start + count] {
                        let b = prims[pi].shape.bounding_box().unwrap();
                        assert_eq!(node.bbox.union(&b), node.bbox);
                    }
                }
            }
        }
    }

    #[test]
    fn identical_primitives_still_build_bounded_tree() {
        // všechna těžiště stejná → SAH nedokáže dělit, musí se použít dělení napůl
        let prims: Vec<Primitive> = (0..1000)
            .map(|_| Primitive::new(Shape::Sphere(Sphere::new(Vec3::ZERO, 1.0)), 0))
            .collect();
        let bvh = Bvh::build(&prims);
        assert_eq!(bvh.primitive_count(), 1000);
        assert!(bvh.depth() < STACK_SIZE / 2);
        let ray = Ray::new(Vec3::new(0.0, 0.0, -5.0), Vec3::new(0.0, 0.0, 1.0));
        let hit = bvh.hit(&prims, &ray, 0.0, f64::INFINITY).unwrap();
        assert!((hit.t - 4.0).abs() < 1e-9);
    }

    #[test]
    fn nearest_of_overlapping_spheres_is_returned() {
        let prims = spheres(30);
        let bvh = Bvh::build(&prims);
        // paprsek podél osy x protne koule 0..9 v první řadě; nejbližší je koule 0
        let ray = Ray::new(Vec3::new(-10.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let hit = bvh.hit(&prims, &ray, 0.0, f64::INFINITY).unwrap();
        assert_eq!(hit.primitive, 0);
        assert!((hit.t - 9.0).abs() < 1e-9);
        // a z opačné strany koule 9
        let ray = Ray::new(Vec3::new(40.0, 0.0, 0.0), Vec3::new(-1.0, 0.0, 0.0));
        let hit = bvh.hit(&prims, &ray, 0.0, f64::INFINITY).unwrap();
        assert_eq!(hit.primitive, 9);
    }
}
