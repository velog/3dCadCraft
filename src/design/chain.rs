//! Roller chain drives (spec 6.2-design-calculators §3.8).
//!
//! Sources (public domain): *Machinery's Handbook*, E. Oberg and F. D.
//! Jones, 1924 edition, "Chain Transmission": the sprocket's pitch diameter
//! P / sin(180° / N), its bottom diameter (pitch diameter less the roller)
//! and outside diameter (pitch diameter plus the roller, less E below 17
//! teeth); the chain's length in pitches 2C + (N + n)/2 + ((N − n)/2π)² / C
//! and its exact form over the arcs of contact; the length in an even number
//! of pitches (an odd one needs an offset link); the chain pull C = 33 000 H
//! / V; the pull kept a small fraction of the ultimate strength and under
//! about 1000 lb per square inch of projected pin area (2000–3000 at slow
//! speeds). D. S. Kimball, J. H. Barr, *Elements of Machine Design*, 1909,
//! §153–155: a tooth's flank struck from the centre of the neighbouring
//! roller, so a roller swings into its seat.
//!
//! The path round the sprockets is [`super::belt::path`] over their pitch
//! circles; links on a sprocket count z θ / 2π (the chain lies as a polygon
//! of whole pitches there, so the arc of contact is counted in pitches).
//!
//! Chain sizes: the widely published ISO 606 numbers (A series = ANSI 40 …
//! 120, B series = European): dimensions, tensile strengths and typical
//! masses only.

use std::f64::consts::PI;

use super::belt::{Path, Pulley, path, positive};

/// One chain size (single strand) of ISO 606.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainSize {
    /// Name (`08B`, `16A`…).
    pub name: &'static str,
    /// Pitch p, mm.
    pub pitch: f64,
    /// Roller diameter d1, mm.
    pub roller: f64,
    /// Inner width between the inner plates b1, mm.
    pub inner_width: f64,
    /// Pin diameter d2, mm.
    pub pin: f64,
    /// Width over the inner link b2 (the pin's bearing length), mm.
    pub bearing_length: f64,
    /// Plate height h2, mm.
    pub plate: f64,
    /// Transverse pitch pt of multi-strand chains, mm.
    pub strand_pitch: f64,
    /// Minimum tensile strength of one strand, N.
    pub strength: f64,
    /// Typical mass of one strand per metre, kg/m.
    pub mass: f64,
}

#[allow(clippy::too_many_arguments)]
const fn cs(
    name: &'static str,
    pitch: f64,
    roller: f64,
    inner_width: f64,
    pin: f64,
    bearing_length: f64,
    plate: f64,
    strand_pitch: f64,
    strength_kn: f64,
    mass: f64,
) -> ChainSize {
    ChainSize {
        name,
        pitch,
        roller,
        inner_width,
        pin,
        bearing_length,
        plate,
        strand_pitch,
        strength: strength_kn * 1000.0,
        mass,
    }
}

/// ISO 606 roller chains, A series (ANSI 40 … 120) and B series.
pub const CHAINS: &[ChainSize] = &[
    cs("06B", 9.525, 6.35, 5.72, 3.28, 8.53, 8.26, 10.24, 9.0, 0.41),
    cs(
        "08A", 12.7, 7.92, 7.85, 3.98, 11.18, 12.07, 14.38, 13.9, 0.60,
    ),
    cs(
        "08B", 12.7, 8.51, 7.75, 4.45, 11.30, 11.81, 13.92, 18.0, 0.70,
    ),
    cs(
        "10A", 15.875, 10.16, 9.40, 5.09, 13.84, 15.09, 18.11, 21.8, 1.00,
    ),
    cs(
        "10B", 15.875, 10.16, 9.65, 5.08, 13.28, 14.73, 16.59, 22.4, 0.95,
    ),
    cs(
        "12A", 19.05, 11.91, 12.57, 5.96, 17.75, 18.08, 22.78, 31.3, 1.50,
    ),
    cs(
        "12B", 19.05, 12.07, 11.68, 5.72, 15.62, 16.13, 19.46, 29.0, 1.25,
    ),
    cs(
        "16A", 25.4, 15.88, 15.75, 7.94, 22.61, 24.13, 29.29, 55.6, 2.60,
    ),
    cs(
        "16B", 25.4, 15.88, 17.02, 8.28, 25.40, 21.08, 31.88, 60.0, 2.70,
    ),
    cs(
        "20A", 31.75, 19.05, 18.90, 9.54, 27.46, 30.18, 35.76, 87.0, 3.80,
    ),
    cs(
        "20B", 31.75, 19.05, 19.56, 10.19, 29.01, 26.42, 36.45, 95.0, 3.60,
    ),
    cs(
        "24A", 38.1, 22.23, 25.22, 11.11, 35.46, 36.20, 45.44, 125.0, 5.60,
    ),
    cs(
        "24B", 38.1, 25.40, 25.40, 14.63, 37.92, 33.40, 48.36, 160.0, 6.70,
    ),
];

/// A chain size by name.
pub fn chain(name: &str) -> Option<&'static ChainSize> {
    CHAINS.iter().find(|c| c.name.eq_ignore_ascii_case(name))
}

/// Inches to millimetres.
const INCH: f64 = 25.4;

impl ChainSize {
    /// A sprocket's pitch diameter P / sin(180° / N), mm.
    pub fn pitch_diameter(&self, teeth: u32) -> f64 {
        self.pitch / (PI / teeth as f64).sin()
    }

    /// A sprocket's bottom diameter: the pitch diameter less the roller, mm.
    pub fn bottom_diameter(&self, teeth: u32) -> f64 {
        self.pitch_diameter(teeth) - self.roller
    }

    /// A sprocket's outside diameter: the pitch diameter plus the roller,
    /// less E for 8 … 16 teeth (Machinery's Handbook 1924, "Values of E":
    /// 0.062 / 0.031 in up to ¾ in pitch, 0.125 / 0.062 in from 1 in).
    pub fn outside_diameter(&self, teeth: u32) -> f64 {
        let coarse = self.pitch >= INCH - 1e-6;
        let e = match teeth {
            0..=12 => {
                if coarse {
                    0.125
                } else {
                    0.062
                }
            }
            13..=16 => {
                if coarse {
                    0.062
                } else {
                    0.031
                }
            }
            _ => 0.0,
        };
        self.pitch_diameter(teeth) + self.roller - e * INCH
    }

    /// The width over a sprocket's teeth for `strands`, mm (ours: 0.9 b1
    /// per strand, strands `strand_pitch` apart).
    pub fn tooth_width(&self, strands: u32) -> f64 {
        (strands.max(1) - 1) as f64 * self.strand_pitch + 0.9 * self.inner_width
    }
}

/// The chain's length in pitches over two sprockets, `c` the centre
/// distance in pitches (Machinery's Handbook 1924, "Length of Driving
/// Chain", the approximate formula).
pub fn links_approx(big: u32, small: u32, c: f64) -> f64 {
    let (n1, n2) = (big.max(small) as f64, big.min(small) as f64);
    let k = (n1 - n2) / (2.0 * PI);
    2.0 * c + (n1 + n2) / 2.0 + k * k / c
}

/// The sprockets as pulleys of their pitch radii.
pub fn pulleys(size: &ChainSize, centers: &[[f64; 2]], teeth: &[u32]) -> Vec<Pulley> {
    centers
        .iter()
        .zip(teeth)
        .map(|(c, z)| Pulley::new(*c, size.pitch_diameter(*z) / 2.0))
        .collect()
}

/// The chain's length in pitches along `p` (spans over the pitch circles'
/// tangents, z θ / 2π on each sprocket: the exact formula of Machinery's
/// Handbook 1924 for two).
pub fn links(size: &ChainSize, p: &Path, teeth: &[u32]) -> f64 {
    let spans: f64 = p.spans.iter().map(|s| s.length()).sum();
    let arcs: f64 = (0..p.pulleys.len())
        .map(|i| teeth.get(i).copied().unwrap_or(0) as f64 * p.wrap(i) / (2.0 * PI))
        .sum();
    spans / size.pitch + arcs
}

/// How the number of links is rounded (Inventor's Chain Links option).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkRule {
    /// The nearest even number (no offset link).
    EvenOnly,
    /// The nearest whole number.
    OddOrEven,
}

/// `links` rounded by `rule`.
pub fn round_links(links: f64, rule: LinkRule) -> u32 {
    match rule {
        LinkRule::EvenOnly => ((links / 2.0).round() * 2.0).max(2.0) as u32,
        LinkRule::OddOrEven => links.round().max(2.0) as u32,
    }
}

/// The inputs of a chain calculation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChainLoad {
    /// Power at the driving sprocket, W.
    pub power: f64,
    /// Speed of the driving sprocket, rpm.
    pub speed: f64,
    /// Service factor (≥ 1).
    pub service: f64,
    /// Number of strands.
    pub strands: u32,
    /// Efficiency of the drive.
    pub efficiency: f64,
    /// Smallest static safety factor accepted.
    pub min_safety: f64,
    /// Allowed pressure on the pins' projected area, MPa.
    pub allowed_pressure: f64,
}

/// The results of a chain calculation.
#[derive(Clone, Debug, PartialEq)]
pub struct ChainResult {
    /// Chain speed, m/s (mean, over the pitch circle).
    pub velocity: f64,
    /// Effective pull with the service factor, N.
    pub pull: f64,
    /// Centrifugal force, N.
    pub centrifugal: f64,
    /// Greatest tension in a span, N.
    pub max_tension: f64,
    /// Static safety factor: strength / greatest tension.
    pub safety: f64,
    /// Pressure on the pins' projected area, MPa.
    pub pressure: f64,
    /// Teeth in contact on each sprocket.
    pub in_contact: Vec<u32>,
    /// Speed of each sprocket, rpm.
    pub speeds: Vec<f64>,
    /// Torque at each sprocket, N·m.
    pub torques: Vec<f64>,
    /// The chain's speed varies by this fraction as each link climbs on
    /// the smallest sprocket (1 − cos(180° / z)).
    pub chordal: f64,
}

/// The chain check: `teeth` per sprocket, the driver first.
pub fn check(
    size: &ChainSize,
    p: &Path,
    teeth: &[u32],
    load: &ChainLoad,
) -> Result<ChainResult, String> {
    if !positive(load.power) || !positive(load.speed) {
        return Err("power and speed must be positive".into());
    }
    let z1 = *teeth.first().ok_or("no driving sprocket")?;
    if z1 < 6 {
        return Err("a sprocket needs at least 6 teeth".into());
    }
    let strands = load.strands.max(1) as f64;
    let velocity = z1 as f64 * size.pitch * 1e-3 * load.speed / 60.0;
    let pull = load.power * load.service.max(1.0) / velocity;
    let centrifugal = size.mass * strands * velocity * velocity;
    let max_tension = pull + centrifugal;
    let safety = size.strength * strands / max_tension;
    let pressure = pull / (size.pin * size.bearing_length * strands);
    let in_contact = (0..p.pulleys.len())
        .map(|i| {
            let z = teeth.get(i).copied().unwrap_or(0) as f64;
            (z * p.wrap(i) / (2.0 * PI) + 1e-9).floor() as u32
        })
        .collect();
    let speeds = teeth
        .iter()
        .map(|&z| {
            if z > 0 {
                load.speed * z1 as f64 / z as f64
            } else {
                0.0
            }
        })
        .collect();
    let t1 = load.power / (2.0 * PI * load.speed / 60.0);
    let torques = teeth
        .iter()
        .enumerate()
        .map(|(i, &z)| {
            if i == 0 {
                t1
            } else {
                -t1 * load.efficiency * z as f64 / z1 as f64
            }
        })
        .collect();
    let smallest = teeth.iter().copied().filter(|&z| z > 0).min().unwrap_or(z1);
    Ok(ChainResult {
        velocity,
        pull,
        centrifugal,
        max_tension,
        safety,
        pressure,
        in_contact,
        speeds,
        torques,
        chordal: 1.0 - (PI / smallest as f64).cos(),
    })
}

/// The centre distance of two sprockets for a chain of `links` pitches.
pub fn centre_distance(size: &ChainSize, big: u32, small: u32, links: u32) -> Result<f64, String> {
    let (r1, r2) = (
        size.pitch_diameter(small) / 2.0,
        size.pitch_diameter(big) / 2.0,
    );
    let f = |c: f64| -> Result<f64, String> {
        let q = [Pulley::new([0.0, 0.0], r1), Pulley::new([c, 0.0], r2)];
        Ok(self::links(size, &path(&q)?, &[small, big]) - links as f64)
    };
    let mut lo = (r2 - r1).abs() + 1e-3;
    if f(lo)? > 0.0 {
        return Err(format!(
            "{links} links are too few for {small} and {big} teeth"
        ));
    }
    let mut hi = lo.max(1.0) * 2.0;
    while f(hi)? < 0.0 {
        hi *= 2.0;
        if hi > 1e7 {
            return Err("no centre distance fits".into());
        }
    }
    for _ in 0..100 {
        let m = 0.5 * (lo + hi);
        if f(m)? < 0.0 {
            lo = m;
        } else {
            hi = m;
        }
    }
    Ok(0.5 * (lo + hi))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol
    }

    #[test]
    fn sprocket_diameters() {
        let c = chain("08B").unwrap();
        // 1/2 in pitch, 19 teeth: P / sin(180°/19).
        let d = c.pitch_diameter(19);
        assert!(close(d, 12.7 / (PI / 19.0).sin(), 1e-12));
        assert!(close(d, 77.16, 0.01), "{d}");
        assert!(close(c.bottom_diameter(19), d - 8.51, 1e-12));
        assert!(close(c.outside_diameter(19), d + 8.51, 1e-12));
        // Below 17 teeth the outside is reduced by E.
        assert!(close(
            c.outside_diameter(12),
            c.pitch_diameter(12) + 8.51 - 0.062 * 25.4,
            1e-12
        ));
        let c = chain("16A").unwrap();
        assert!(close(
            c.outside_diameter(15),
            c.pitch_diameter(15) + 15.88 - 0.062 * 25.4,
            1e-12
        ));
    }

    #[test]
    fn links_of_machinerys_handbook() {
        // C = 40 pitches, 40 and 20 teeth: 80 + 30 + (20/2π)²/40 = 110.25.
        assert!(close(links_approx(40, 20, 40.0), 110.253, 1e-3));
        let c = chain("10A").unwrap();
        let ps = pulleys(c, &[[0.0, 0.0], [40.0 * c.pitch, 0.0]], &[20, 40]);
        let p = path(&ps).unwrap();
        let exact = links(c, &p, &[20, 40]);
        // The exact formula: (180 + 2α)/360 N + (180 − 2α)/360 n + 2 D cos α / P.
        let (rr, r) = (ps[1].radius, ps[0].radius);
        let a = ((rr - r) / (40.0 * c.pitch)).asin();
        let mh = (PI + 2.0 * a) / (2.0 * PI) * 40.0
            + (PI - 2.0 * a) / (2.0 * PI) * 20.0
            + 2.0 * 40.0 * a.cos();
        assert!(close(exact, mh, 1e-9));
        // The approximate formula is within a tenth of a link here.
        assert!(close(exact, 110.253, 0.1), "{exact}");
        assert_eq!(round_links(exact, LinkRule::EvenOnly), 110);
        assert_eq!(round_links(111.4, LinkRule::OddOrEven), 111);
        assert_eq!(round_links(111.4, LinkRule::EvenOnly), 112);
        let cd = centre_distance(c, 40, 20, 110).unwrap();
        let back = links(
            c,
            &path(&pulleys(c, &[[0.0, 0.0], [cd, 0.0]], &[20, 40])).unwrap(),
            &[20, 40],
        );
        assert!(close(back, 110.0, 1e-6));
        assert!(cd < 40.0 * c.pitch);
    }

    #[test]
    fn chain_check() {
        let c = chain("08B").unwrap();
        let ps = pulleys(c, &[[0.0, 0.0], [500.0, 0.0]], &[19, 38]);
        let p = path(&ps).unwrap();
        let load = ChainLoad {
            power: 3000.0,
            speed: 700.0,
            service: 1.3,
            strands: 1,
            efficiency: 0.98,
            min_safety: 8.0,
            allowed_pressure: 6.9,
        };
        let r = check(c, &p, &[19, 38], &load).unwrap();
        // v = z p n / 60: 19 × 12.7 mm × 700 / 60 = 2.815 m/s.
        assert!(close(r.velocity, 19.0 * 12.7e-3 * 700.0 / 60.0, 1e-12));
        // The chain pull P / v (MH: C = 33 000 H / V in its units).
        assert!(close(r.pull, 3900.0 / r.velocity, 1e-9));
        assert!(close(r.safety, 18000.0 / (r.pull + r.centrifugal), 1e-9));
        assert!(close(r.pressure, r.pull / (4.45 * 11.30), 1e-9));
        assert!(close(r.speeds[1], 350.0, 1e-12));
        assert!(
            r.in_contact[0] >= 9 && r.in_contact[0] <= 10,
            "{:?}",
            r.in_contact
        );
        assert!(close(r.chordal, 1.0 - (PI / 19.0).cos(), 1e-12));
        // Two strands carry twice.
        let r2 = check(c, &p, &[19, 38], &ChainLoad { strands: 2, ..load }).unwrap();
        assert!(r2.safety > 1.9 * r.safety);
    }
}
