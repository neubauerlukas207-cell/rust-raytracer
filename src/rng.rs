//! Malý deterministický generátor náhodných čísel (xoshiro256**).
//!
//! Vlastní implementace místo crate `rand`: render musí být pro stejný seed
//! bit po bitu stejný bez ohledu na verzi závislostí a počet vláken.

use crate::vec3::Vec3;
use std::f64::consts::TAU;

#[derive(Debug, Clone)]
pub struct Rng {
    s: [u64; 4],
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut sm = seed;
        let s = [
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
            splitmix64(&mut sm),
        ];
        Rng { s }
    }

    /// Nezávislý proud pro jeden pixel – výsledek nezávisí na pořadí,
    /// v jakém vlákna pixely zpracují.
    pub fn for_pixel(seed: u64, x: usize, y: usize) -> Self {
        let mut h = seed;
        let a = splitmix64(&mut h);
        let mut p = ((y as u64) << 32) | (x as u64 & 0xFFFF_FFFF);
        let b = splitmix64(&mut p);
        Rng::new(a ^ b)
    }

    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    /// Rovnoměrně v intervalu `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }

    /// Rovnoměrně v intervalu `[min, max)`.
    pub fn range(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * self.next_f64()
    }

    /// Rovnoměrně rozložený jednotkový vektor (bod na jednotkové sféře).
    pub fn unit_vector(&mut self) -> Vec3 {
        let z = 1.0 - 2.0 * self.next_f64();
        let r = (1.0 - z * z).max(0.0).sqrt();
        let phi = TAU * self.next_f64();
        Vec3::new(r * phi.cos(), r * phi.sin(), z)
    }

    /// Rovnoměrně rozložený bod v jednotkovém kruhu v rovině z = 0.
    pub fn in_unit_disk(&mut self) -> Vec3 {
        loop {
            let p = Vec3::new(self.range(-1.0, 1.0), self.range(-1.0, 1.0), 0.0);
            if p.length_squared() < 1.0 {
                return p;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_gives_same_sequence() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        let mut c = Rng::new(8);
        let xs: Vec<u64> = (0..16).map(|_| a.next_u64()).collect();
        let ys: Vec<u64> = (0..16).map(|_| b.next_u64()).collect();
        let zs: Vec<u64> = (0..16).map(|_| c.next_u64()).collect();
        assert_eq!(xs, ys);
        assert_ne!(xs, zs);
    }

    #[test]
    fn floats_are_in_unit_interval_with_plausible_mean() {
        let mut rng = Rng::new(1);
        let n = 100_000;
        let mut sum = 0.0;
        for _ in 0..n {
            let v = rng.next_f64();
            assert!((0.0..1.0).contains(&v));
            sum += v;
        }
        let mean = sum / n as f64;
        assert!((mean - 0.5).abs() < 0.01, "průměr {mean}");
    }

    #[test]
    fn unit_vectors_are_unit_and_centered() {
        let mut rng = Rng::new(3);
        let mut sum = Vec3::ZERO;
        let n = 50_000;
        for _ in 0..n {
            let v = rng.unit_vector();
            assert!((v.length() - 1.0).abs() < 1e-9);
            sum += v;
        }
        // rovnoměrné rozložení na sféře má střed v počátku
        assert!((sum / n as f64).length() < 0.02);
    }

    #[test]
    fn neighbouring_pixels_get_different_streams() {
        let a = Rng::for_pixel(1, 10, 20).next_u64();
        let b = Rng::for_pixel(1, 11, 20).next_u64();
        let c = Rng::for_pixel(1, 10, 21).next_u64();
        let d = Rng::for_pixel(2, 10, 20).next_u64();
        assert!(a != b && a != c && a != d && b != c);
    }
}
