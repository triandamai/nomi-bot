// Written by scripts/tokens.mjs from web/src/lib/ui/tokens.css. Change it there.
#![allow(dead_code)]

use gpui::{rgba, Hsla};

#[derive(Debug, Clone, Copy)]
pub struct GeneratedPalette {
    pub bg: u32,
    pub surface: u32,
    pub surface_2: u32,
    pub surface_hover: u32,
    pub elevated: u32,
    pub border: u32,
    pub border_strong: u32,
    pub input_border: u32,
    pub text: u32,
    pub text_2: u32,
    pub text_3: u32,
    pub accent: u32,
    pub accent_ink: u32,
    pub accent_soft: u32,
    pub accent_text: u32,
    pub warn: u32,
    pub warn_soft: u32,
    pub danger: u32,
    pub danger_soft: u32,
    pub scrim: u32,
    pub shadow: u32,
}

impl GeneratedPalette {
    pub fn hsla(hex: u32) -> Hsla {
        rgba(hex).into()
    }
}

pub const LIGHT_PALETTE: GeneratedPalette = GeneratedPalette {
    bg: 0xFAFAF9FF,
    surface: 0xFFFFFFFF,
    surface_2: 0xF2F2EFFF,
    surface_hover: 0xEDEDEAFF,
    elevated: 0xFFFFFFFF,
    border: 0x00000014,
    border_strong: 0x00000024,
    input_border: 0x00000070,
    text: 0x0E1114FF,
    text_2: 0x474B50FF,
    text_3: 0x63666BFF,
    accent: 0x007F51FF,
    accent_ink: 0xF9FDFBFF,
    accent_soft: 0x008E581C,
    accent_text: 0x00643FFF,
    warn: 0x974D00FF,
    warn_soft: 0xEB9F2C2E,
    danger: 0xC51D28FF,
    danger_soft: 0xD733371A,
    scrim: 0x00000052,
    shadow: 0x00000024,
};

pub const DARK_PALETTE: GeneratedPalette = GeneratedPalette {
    bg: 0x080A0CFF,
    surface: 0x131519FF,
    surface_2: 0x1A1D21FF,
    surface_hover: 0x1F2227FF,
    elevated: 0x171A1EFF,
    border: 0xFFFFFF14,
    border_strong: 0xFFFFFF24,
    input_border: 0xFFFFFF5C,
    text: 0xEEF0F3FF,
    text_2: 0xB1B4B9FF,
    text_3: 0x92959AFF,
    accent: 0x3FCF95FF,
    accent_ink: 0x010F07FF,
    accent_soft: 0x3FCF9524,
    accent_text: 0x6BDEAAFF,
    warn: 0xF2B54AFF,
    warn_soft: 0xF2B54A24,
    danger: 0xFD736FFF,
    danger_soft: 0xFD736F24,
    scrim: 0x0000008F,
    shadow: 0x00000099,
};

pub const R_SM: f32 = 8.0;
pub const R_MD: f32 = 12.0;
pub const R_LG: f32 = 16.0;
pub const R_SHEET: f32 = 24.0;
pub const R_PILL: f32 = 999.0;
pub const TEXT_LG: f32 = 18.0;
pub const TEXT_MD: f32 = 14.0;
pub const TEXT_SM: f32 = 12.0;
pub const TEXT_INPUT_TOUCH: f32 = 16.0;
pub const DUR_FAST_MS: u64 = 120;
pub const DUR_BASE_MS: u64 = 180;
pub const DUR_SHEET_MS: u64 = 400;
pub const TOPBAR_H: f32 = 56.0;
pub const RAIL_W: f32 = 224.0;
pub const LIST_W: f32 = 320.0;
pub const TOUCH: f32 = 44.0;
