use gpui::{linear_color_stop, linear_gradient, rgb, Background, Hsla};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
use std::sync::OnceLock;

use crate::ds::tokens::CrewId;

pub const SHAPE_VIEW: f32 = 48.0;
pub const SHAPE_CENTER: f32 = 24.0;
pub const SHAPE_RADIUS: f32 = 20.0;
pub const SHAPE_POINTS: usize = 120;

pub const FACE_COLOR_HEX: u32 = 0x062019;
pub const LEFT_EYE_X: f32 = 19.0;
pub const RIGHT_EYE_X: f32 = 29.0;
pub const EYE_Y: f32 = 22.0;
pub const LIVE_EYE_W: f32 = 2.4;
pub const LIVE_EYE_H: f32 = 6.4;
pub const DOT_EYE_RADIUS: f32 = 2.6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentShapeName {
    Cookie9,
    Sunny8,
    Cookie6,
    Clover4,
    Flower5,
    Circle,
    Sunny12,
    Clover3,
    Puffy7,
    Burst16,
    Wave10,
    SoftSquare,
    SoftTriangle,
    Pentagon,
    Pill,
}

impl AgentShapeName {
    pub const ALL: &'static [AgentShapeName] = &[
        AgentShapeName::Cookie9,
        AgentShapeName::Sunny8,
        AgentShapeName::Cookie6,
        AgentShapeName::Clover4,
        AgentShapeName::Flower5,
        AgentShapeName::Circle,
        AgentShapeName::Sunny12,
        AgentShapeName::Clover3,
        AgentShapeName::Puffy7,
        AgentShapeName::Burst16,
        AgentShapeName::Wave10,
        AgentShapeName::SoftSquare,
        AgentShapeName::SoftTriangle,
        AgentShapeName::Pentagon,
        AgentShapeName::Pill,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Cookie9 => "cookie9",
            Self::Sunny8 => "sunny8",
            Self::Cookie6 => "cookie6",
            Self::Clover4 => "clover4",
            Self::Flower5 => "flower5",
            Self::Circle => "circle",
            Self::Sunny12 => "sunny12",
            Self::Clover3 => "clover3",
            Self::Puffy7 => "puffy7",
            Self::Burst16 => "burst16",
            Self::Wave10 => "wave10",
            Self::SoftSquare => "soft-square",
            Self::SoftTriangle => "soft-triangle",
            Self::Pentagon => "pentagon",
            Self::Pill => "pill",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Cookie9 => "Cookie 9",
            Self::Sunny8 => "Sunny 8",
            Self::Cookie6 => "Cookie 6",
            Self::Clover4 => "Clover 4",
            Self::Flower5 => "Flower 5",
            Self::Circle => "Circle",
            Self::Sunny12 => "Sunny 12",
            Self::Clover3 => "Clover 3",
            Self::Puffy7 => "Puffy 7",
            Self::Burst16 => "Burst 16",
            Self::Wave10 => "Wave 10",
            Self::SoftSquare => "Square",
            Self::SoftTriangle => "Triangle",
            Self::Pentagon => "Pentagon",
            Self::Pill => "Pill",
        }
    }

    pub fn parse(slug: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|s| s.slug() == slug)
    }

    pub fn index(self) -> usize {
        match self {
            Self::Cookie9 => 0,
            Self::Sunny8 => 1,
            Self::Cookie6 => 2,
            Self::Clover4 => 3,
            Self::Flower5 => 4,
            Self::Circle => 5,
            Self::Sunny12 => 6,
            Self::Clover3 => 7,
            Self::Puffy7 => 8,
            Self::Burst16 => 9,
            Self::Wave10 => 10,
            Self::SoftSquare => 11,
            Self::SoftTriangle => 12,
            Self::Pentagon => 13,
            Self::Pill => 14,
        }
    }

    pub fn polar_spec(self) -> (f32, f32, f32) {
        match self {
            Self::Cookie9 => (9.0, 0.09, 0.0),
            Self::Sunny8 => (8.0, 0.06, 0.0),
            Self::Cookie6 => (6.0, 0.10, 0.0),
            Self::Clover4 => (4.0, 0.20, 0.0),
            Self::Flower5 => (5.0, 0.16, 0.0),
            Self::Circle => (1.0, 0.0, 0.0),
            Self::Sunny12 => (12.0, 0.045, 0.0),
            Self::Clover3 => (3.0, 0.19, -FRAC_PI_2),
            Self::Puffy7 => (7.0, 0.13, 0.0),
            Self::Burst16 => (16.0, 0.055, 0.0),
            Self::Wave10 => (10.0, 0.08, 0.0),
            Self::SoftSquare => (4.0, 0.075, FRAC_PI_4),
            Self::SoftTriangle => (3.0, 0.12, -FRAC_PI_2),
            Self::Pentagon => (5.0, 0.055, -FRAC_PI_2),
            Self::Pill => (2.0, 0.17, 0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentTone {
    Glow,
    Ember,
    Tide,
    Sky,
    Bloom,
    Dusk,
    Citrus,
    Slate,
}

impl AgentTone {
    pub const ALL: &'static [AgentTone] = &[
        AgentTone::Glow,
        AgentTone::Ember,
        AgentTone::Tide,
        AgentTone::Sky,
        AgentTone::Bloom,
        AgentTone::Dusk,
        AgentTone::Citrus,
        AgentTone::Slate,
    ];

    pub fn slug(self) -> &'static str {
        match self {
            Self::Glow => "glow",
            Self::Ember => "ember",
            Self::Tide => "tide",
            Self::Sky => "sky",
            Self::Bloom => "bloom",
            Self::Dusk => "dusk",
            Self::Citrus => "citrus",
            Self::Slate => "slate",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Glow => "Glow",
            Self::Ember => "Ember",
            Self::Tide => "Tide",
            Self::Sky => "Sky",
            Self::Bloom => "Bloom",
            Self::Dusk => "Dusk",
            Self::Citrus => "Citrus",
            Self::Slate => "Slate",
        }
    }

    pub fn parse(slug: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|t| t.slug() == slug)
    }

    pub fn gradient_stops(self) -> (u32, u32) {
        match self {
            Self::Glow => (0xBCEF78, 0x1DB9A0),
            Self::Ember => (0xFFD27A, 0xFF7A4A),
            Self::Tide => (0xC4F3EA, 0x3FB8C8),
            Self::Sky => (0xD6ECFF, 0x7AB0FF),
            Self::Bloom => (0xFFD9E2, 0xFF8FA8),
            Self::Dusk => (0xE6DCFF, 0x9B7BFF),
            Self::Citrus => (0xFFF4A3, 0xFFC23C),
            Self::Slate => (0xDDE6EC, 0x7D93A3),
        }
    }

    pub fn gradient_background(self) -> Background {
        let (from, to) = self.gradient_stops();
        linear_gradient(
            135.0,
            linear_color_stop(rgb(from), 0.0),
            linear_color_stop(rgb(to), 1.0),
        )
    }

    pub fn body_hex(self) -> &'static str {
        match self {
            Self::Glow => "#5BE08F",
            Self::Ember => "#FFA462",
            Self::Tide => "#82D6D9",
            Self::Sky => "#A8CEFF",
            Self::Bloom => "#FFB4C5",
            Self::Dusk => "#C1ABFF",
            Self::Citrus => "#FFDB70",
            Self::Slate => "#ADBCC8",
        }
    }

    pub fn body_color(self) -> Hsla {
        let hex = match self {
            Self::Glow => 0x5BE08F,
            Self::Ember => 0xFFA462,
            Self::Tide => 0x82D6D9,
            Self::Sky => 0xA8CEFF,
            Self::Bloom => 0xFFB4C5,
            Self::Dusk => 0xC1ABFF,
            Self::Citrus => 0xFFDB70,
            Self::Slate => 0xADBCC8,
        };
        rgb(hex).into()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentMotion {
    Spin,
    Wobble,
    Bounce,
    Pulse,
    Orbit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentLook {
    pub shape: AgentShapeName,
    pub tone: AgentTone,
    #[allow(dead_code)]
    pub motion: AgentMotion,
}

pub fn crew_look(crew: CrewId) -> AgentLook {
    match crew {
        CrewId::Nomi => AgentLook {
            shape: AgentShapeName::Cookie9,
            tone: AgentTone::Glow,
            motion: AgentMotion::Spin,
        },
        CrewId::Koda => AgentLook {
            shape: AgentShapeName::Cookie6,
            tone: AgentTone::Tide,
            motion: AgentMotion::Spin,
        },
        CrewId::Dana => AgentLook {
            shape: AgentShapeName::Sunny8,
            tone: AgentTone::Ember,
            motion: AgentMotion::Spin,
        },
        CrewId::Kala => AgentLook {
            shape: AgentShapeName::Clover3,
            tone: AgentTone::Citrus,
            motion: AgentMotion::Pulse,
        },
        CrewId::Rena => AgentLook {
            shape: AgentShapeName::Clover4,
            tone: AgentTone::Sky,
            motion: AgentMotion::Spin,
        },
        CrewId::Tara => AgentLook {
            shape: AgentShapeName::Puffy7,
            tone: AgentTone::Sky,
            motion: AgentMotion::Bounce,
        },
        CrewId::Maya => AgentLook {
            shape: AgentShapeName::SoftSquare,
            tone: AgentTone::Slate,
            motion: AgentMotion::Wobble,
        },
        CrewId::Raga => AgentLook {
            shape: AgentShapeName::Burst16,
            tone: AgentTone::Bloom,
            motion: AgentMotion::Pulse,
        },
        CrewId::Personality => AgentLook {
            shape: AgentShapeName::Flower5,
            tone: AgentTone::Bloom,
            motion: AgentMotion::Spin,
        },
        CrewId::Supervisor => AgentLook {
            shape: AgentShapeName::Sunny12,
            tone: AgentTone::Dusk,
            motion: AgentMotion::Orbit,
        },
        CrewId::Iris => AgentLook {
            shape: AgentShapeName::Clover3,
            tone: AgentTone::Dusk,
            motion: AgentMotion::Orbit,
        },
        CrewId::Sora => AgentLook {
            shape: AgentShapeName::Wave10,
            tone: AgentTone::Dusk,
            motion: AgentMotion::Spin,
        },
    }
}

pub fn polar_points(shape: AgentShapeName) -> Vec<(f32, f32)> {
    let (lobes, amplitude, phase) = shape.polar_spec();
    let mut points = Vec::with_capacity(SHAPE_POINTS);
    for i in 0..SHAPE_POINTS {
        let theta = TAU * (i as f32) / (SHAPE_POINTS as f32);
        let r = SHAPE_RADIUS * (1.0 + amplitude * (lobes * (theta - phase)).cos());
        points.push((SHAPE_CENTER + r * theta.cos(), SHAPE_CENTER + r * theta.sin()));
    }
    points
}

pub fn cached_polar_points(shape: AgentShapeName) -> &'static [(f32, f32)] {
    static CACHE: OnceLock<[Vec<(f32, f32)>; 15]> = OnceLock::new();
    let table = CACHE.get_or_init(|| std::array::from_fn(|i| polar_points(AgentShapeName::ALL[i])));
    table[shape.index()].as_slice()
}

pub fn resolve_agent_look(id: &str, seed: &str) -> (AgentShapeName, AgentTone) {
    if let Some((s, t)) = seed.split_once(':') {
        if let (Some(shape), Some(tone)) = (AgentShapeName::parse(s), AgentTone::parse(t)) {
            return (shape, tone);
        }
    }
    let look = crew_look(CrewId::from_agent(id, seed));
    (look.shape, look.tone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_fifteen_shapes_stay_within_view_box() {
        assert_eq!(AgentShapeName::ALL.len(), 15);
        for shape in AgentShapeName::ALL {
            let pts = polar_points(*shape);
            assert_eq!(pts.len(), SHAPE_POINTS);
            for (x, y) in pts {
                assert!((0.0..=SHAPE_VIEW).contains(&x), "{shape:?} x out of bounds: {x}");
                assert!((0.0..=SHAPE_VIEW).contains(&y), "{shape:?} y out of bounds: {y}");
            }
        }
    }

    #[test]
    fn circle_and_cookie9_match_exact_polar_formula() {
        for (x, y) in polar_points(AgentShapeName::Circle) {
            let r = ((x - SHAPE_CENTER).powi(2) + (y - SHAPE_CENTER).powi(2)).sqrt();
            assert!((r - SHAPE_RADIUS).abs() < 0.01);
        }
        let cookie9 = polar_points(AgentShapeName::Cookie9);
        let (x0, y0) = cookie9[0];
        assert!((x0 - (SHAPE_CENTER + SHAPE_RADIUS * 1.09)).abs() < 0.01);
        assert!((y0 - SHAPE_CENTER).abs() < 0.01);
    }

    #[test]
    fn crew_looks_match_nomi_shapes_ts_mapping() {
        assert_eq!(crew_look(CrewId::Nomi).shape, AgentShapeName::Cookie9);
        assert_eq!(crew_look(CrewId::Nomi).tone, AgentTone::Glow);
        assert_eq!(crew_look(CrewId::Koda).shape, AgentShapeName::Cookie6);
        assert_eq!(crew_look(CrewId::Koda).tone, AgentTone::Tide);
        assert_eq!(crew_look(CrewId::Dana).shape, AgentShapeName::Sunny8);
        assert_eq!(crew_look(CrewId::Dana).tone, AgentTone::Ember);
        assert_eq!(crew_look(CrewId::Kala).shape, AgentShapeName::Clover3);
        assert_eq!(crew_look(CrewId::Kala).tone, AgentTone::Citrus);
        assert_eq!(crew_look(CrewId::Rena).shape, AgentShapeName::Clover4);
        assert_eq!(crew_look(CrewId::Rena).tone, AgentTone::Sky);
        assert_eq!(crew_look(CrewId::Sora).shape, AgentShapeName::Wave10);
        assert_eq!(crew_look(CrewId::Sora).tone, AgentTone::Dusk);
    }

    #[test]
    fn shape_and_tone_slugs_round_trip_and_resolve_custom_seed() {
        for shape in AgentShapeName::ALL {
            assert_eq!(AgentShapeName::parse(shape.slug()), Some(*shape));
        }
        for tone in AgentTone::ALL {
            assert_eq!(AgentTone::parse(tone.slug()), Some(*tone));
            assert!(tone.body_hex().starts_with('#'));
        }
        assert_eq!(
            resolve_agent_look("custom-1", "clover4:bloom"),
            (AgentShapeName::Clover4, AgentTone::Bloom)
        );
        assert_eq!(
            resolve_agent_look("atlas", "atlas"),
            (AgentShapeName::Cookie9, AgentTone::Glow)
        );
    }

    #[test]
    fn cached_polar_points_match_fresh_computation_for_all_shapes() {
        for (idx, shape) in AgentShapeName::ALL.iter().enumerate() {
            assert_eq!(shape.index(), idx);
            assert_eq!(cached_polar_points(*shape), polar_points(*shape).as_slice());
        }
    }
}
