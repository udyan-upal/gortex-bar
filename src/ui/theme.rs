use gpui::{Hsla, Rgba, WindowAppearance, hsla, rgba};
use std::env;

#[derive(Debug, Clone, Copy)]
pub struct Theme {
    pub is_dark: bool,
    pub bg: Hsla,
    pub popup_bg: Hsla,
    pub text_1: Hsla,
    pub text_2: Hsla,
    pub text_3: Hsla,
    pub hair: Hsla,
    pub fill: Hsla,
    pub fill_hover: Hsla,
    pub seg_on: Hsla,
    pub track: Hsla,
    pub btn_bg: Hsla,
    pub btn_hover: Hsla,
    pub btn_border: Hsla,
    pub accent: Hsla,
    pub switch_on: Hsla,
    pub warn: Hsla,
    pub warn_bg: Hsla,
    pub warn_border: Hsla,
    pub danger: Hsla,
    pub danger_bg: Hsla,
    pub danger_border: Hsla,
    pub toast_bg: Hsla,
    pub toast_border: Hsla,
    pub toast_text: Hsla,
    pub toast_detail: Hsla,
}

fn c(r: u8, g: u8, b: u8, a: f32) -> Hsla {
    Rgba {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a,
    }
    .into()
}

impl Theme {
    pub fn for_appearance(appearance: WindowAppearance) -> Self {
        if let Ok(forced) = env::var("GX_SHOT_THEME") {
            if forced.eq_ignore_ascii_case("light") {
                return Self::light();
            }
            if forced.eq_ignore_ascii_case("dark") {
                return Self::dark();
            }
        }
        match appearance {
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::light(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::dark(),
        }
    }

    pub fn dark() -> Self {
        Self {
            is_dark: true,
            bg: c(30, 31, 34, 0.84),
            popup_bg: c(36, 37, 41, 0.98),
            text_1: c(255, 255, 255, 0.92),
            text_2: c(255, 255, 255, 0.55),
            text_3: c(255, 255, 255, 0.34),
            hair: c(255, 255, 255, 0.09),
            fill: c(255, 255, 255, 0.06),
            fill_hover: c(255, 255, 255, 0.09),
            seg_on: c(255, 255, 255, 0.14),
            track: c(255, 255, 255, 0.09),
            btn_bg: c(255, 255, 255, 0.08),
            btn_hover: c(255, 255, 255, 0.14),
            btn_border: c(255, 255, 255, 0.14),
            accent: rgba(0x32d74bff).into(),
            switch_on: rgba(0x34c759ff).into(),
            warn: rgba(0xff9f0aff).into(),
            warn_bg: c(255, 159, 10, 0.12),
            warn_border: c(255, 159, 10, 0.26),
            danger: rgba(0xff453aff).into(),
            danger_bg: c(255, 69, 58, 0.14),
            danger_border: c(255, 69, 58, 0.32),
            toast_bg: c(20, 20, 22, 0.95),
            toast_border: c(255, 255, 255, 0.12),
            toast_text: c(255, 255, 255, 0.92),
            toast_detail: c(255, 255, 255, 0.52),
        }
    }

    pub fn light() -> Self {
        Self {
            is_dark: false,
            bg: c(250, 250, 252, 0.90),
            popup_bg: c(252, 252, 254, 0.98),
            text_1: c(0, 0, 0, 0.88),
            text_2: c(0, 0, 0, 0.50),
            text_3: c(0, 0, 0, 0.32),
            hair: c(0, 0, 0, 0.07),
            fill: c(0, 0, 0, 0.045),
            fill_hover: c(0, 0, 0, 0.07),
            seg_on: hsla(0.0, 0.0, 1.0, 1.0),
            track: c(0, 0, 0, 0.07),
            btn_bg: c(0, 0, 0, 0.05),
            btn_hover: c(0, 0, 0, 0.09),
            btn_border: c(0, 0, 0, 0.10),
            accent: rgba(0x28cd41ff).into(),
            switch_on: rgba(0x34c759ff).into(),
            warn: rgba(0xff9f0aff).into(),
            warn_bg: c(255, 159, 10, 0.12),
            warn_border: c(255, 159, 10, 0.28),
            danger: rgba(0xff3b30ff).into(),
            danger_bg: c(255, 69, 58, 0.12),
            danger_border: c(255, 69, 58, 0.30),
            toast_bg: c(20, 20, 22, 0.94),
            toast_border: c(255, 255, 255, 0.12),
            toast_text: c(255, 255, 255, 0.92),
            toast_detail: c(255, 255, 255, 0.55),
        }
    }
}
