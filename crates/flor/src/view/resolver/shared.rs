use crate::view::control_state::ControlState;
use flor_base::graphics::FontWeight;
use flor_base::types::Color;

/// Parse state prefix (hover:, focus:, active:, disabled:) from class name
pub fn parse_state_prefix(class: &str) -> (ControlState, &str) {
    if let Some(rest) = class.strip_prefix("hover:") {
        (ControlState::Hover, rest)
    } else if let Some(rest) = class.strip_prefix("focus:") {
        (ControlState::Focus, rest)
    } else if let Some(rest) = class.strip_prefix("active:") {
        (ControlState::Active, rest)
    } else if let Some(rest) = class.strip_prefix("disabled:") {
        (ControlState::Disabled, rest)
    } else {
        (ControlState::Normal, class)
    }
}

// Helper functions for parsing
pub fn extract_bracket_value(s: &str) -> Option<&str> {
    if s.starts_with('[') && s.ends_with(']') {
        Some(&s[1..s.len() - 1])
    } else {
        None
    }
}

/// 解析颜色值
///
/// 支持:
/// - 关键字: `transparent`, `black`, `white`
/// - Hex: `#fff`, `#ffffff`, `[#fff]`
/// - Tailwind: `red-500`, `blue-100`
#[inline]
pub fn parse_color(value: &str) -> Option<Color> {
    // 关键字
    match value {
        "transparent" => return Some(Color::TRANSPARENT),
        "black" => return Some(Color::BLACK),
        "white" => return Some(Color::WHITE),
        _ => {}
    }

    // #hex 或 [#hex]
    if value.starts_with('#') {
        return Color::from_hex_str(value).ok();
    }
    if let Some(inner) = extract_bracket_value(value) {
        if inner.starts_with('#') {
            return Color::from_hex_str(inner).ok();
        }
    }

    // TW 颜色名 (color-shade)
    if let Some(idx) = value.rfind('-') {
        let color_name = &value[..idx];
        let shade = &value[idx + 1..];
        return parse_tw_color(color_name, shade);
    }

    None
}

/// 解析 Tailwind 颜色名
///
/// 例如: `parse_tw_color("red", "500")` -> `Color::RED_500`
#[inline]
pub fn parse_tw_color(color_name: &str, shade: &str) -> Option<Color> {
    macro_rules! match_shade {
        ($shade:expr, $c50:path, $c100:path, $c200:path, $c300:path, $c400:path, $c500:path, $c600:path, $c700:path, $c800:path, $c900:path, $c950:path) => {
            match $shade {
                "50" => Some($c50),
                "100" => Some($c100),
                "200" => Some($c200),
                "300" => Some($c300),
                "400" => Some($c400),
                "500" => Some($c500),
                "600" => Some($c600),
                "700" => Some($c700),
                "800" => Some($c800),
                "900" => Some($c900),
                "950" => Some($c950),
                _ => None,
            }
        };
    }

    match color_name {
        "red" => match_shade!(
            shade,
            Color::RED_50,
            Color::RED_100,
            Color::RED_200,
            Color::RED_300,
            Color::RED_400,
            Color::RED_500,
            Color::RED_600,
            Color::RED_700,
            Color::RED_800,
            Color::RED_900,
            Color::RED_950
        ),
        "orange" => match_shade!(
            shade,
            Color::ORANGE_50,
            Color::ORANGE_100,
            Color::ORANGE_200,
            Color::ORANGE_300,
            Color::ORANGE_400,
            Color::ORANGE_500,
            Color::ORANGE_600,
            Color::ORANGE_700,
            Color::ORANGE_800,
            Color::ORANGE_900,
            Color::ORANGE_950
        ),
        "amber" => match_shade!(
            shade,
            Color::AMBER_50,
            Color::AMBER_100,
            Color::AMBER_200,
            Color::AMBER_300,
            Color::AMBER_400,
            Color::AMBER_500,
            Color::AMBER_600,
            Color::AMBER_700,
            Color::AMBER_800,
            Color::AMBER_900,
            Color::AMBER_950
        ),
        "yellow" => match_shade!(
            shade,
            Color::YELLOW_50,
            Color::YELLOW_100,
            Color::YELLOW_200,
            Color::YELLOW_300,
            Color::YELLOW_400,
            Color::YELLOW_500,
            Color::YELLOW_600,
            Color::YELLOW_700,
            Color::YELLOW_800,
            Color::YELLOW_900,
            Color::YELLOW_950
        ),
        "lime" => match_shade!(
            shade,
            Color::LIME_50,
            Color::LIME_100,
            Color::LIME_200,
            Color::LIME_300,
            Color::LIME_400,
            Color::LIME_500,
            Color::LIME_600,
            Color::LIME_700,
            Color::LIME_800,
            Color::LIME_900,
            Color::LIME_950
        ),
        "green" => match_shade!(
            shade,
            Color::GREEN_50,
            Color::GREEN_100,
            Color::GREEN_200,
            Color::GREEN_300,
            Color::GREEN_400,
            Color::GREEN_500,
            Color::GREEN_600,
            Color::GREEN_700,
            Color::GREEN_800,
            Color::GREEN_900,
            Color::GREEN_950
        ),
        "emerald" => match_shade!(
            shade,
            Color::EMERALD_50,
            Color::EMERALD_100,
            Color::EMERALD_200,
            Color::EMERALD_300,
            Color::EMERALD_400,
            Color::EMERALD_500,
            Color::EMERALD_600,
            Color::EMERALD_700,
            Color::EMERALD_800,
            Color::EMERALD_900,
            Color::EMERALD_950
        ),
        "teal" => match_shade!(
            shade,
            Color::TEAL_50,
            Color::TEAL_100,
            Color::TEAL_200,
            Color::TEAL_300,
            Color::TEAL_400,
            Color::TEAL_500,
            Color::TEAL_600,
            Color::TEAL_700,
            Color::TEAL_800,
            Color::TEAL_900,
            Color::TEAL_950
        ),
        "cyan" => match_shade!(
            shade,
            Color::CYAN_50,
            Color::CYAN_100,
            Color::CYAN_200,
            Color::CYAN_300,
            Color::CYAN_400,
            Color::CYAN_500,
            Color::CYAN_600,
            Color::CYAN_700,
            Color::CYAN_800,
            Color::CYAN_900,
            Color::CYAN_950
        ),
        "sky" => match_shade!(
            shade,
            Color::SKY_50,
            Color::SKY_100,
            Color::SKY_200,
            Color::SKY_300,
            Color::SKY_400,
            Color::SKY_500,
            Color::SKY_600,
            Color::SKY_700,
            Color::SKY_800,
            Color::SKY_900,
            Color::SKY_950
        ),
        "blue" => match_shade!(
            shade,
            Color::BLUE_50,
            Color::BLUE_100,
            Color::BLUE_200,
            Color::BLUE_300,
            Color::BLUE_400,
            Color::BLUE_500,
            Color::BLUE_600,
            Color::BLUE_700,
            Color::BLUE_800,
            Color::BLUE_900,
            Color::BLUE_950
        ),
        "indigo" => match_shade!(
            shade,
            Color::INDIGO_50,
            Color::INDIGO_100,
            Color::INDIGO_200,
            Color::INDIGO_300,
            Color::INDIGO_400,
            Color::INDIGO_500,
            Color::INDIGO_600,
            Color::INDIGO_700,
            Color::INDIGO_800,
            Color::INDIGO_900,
            Color::INDIGO_950
        ),
        "violet" => match_shade!(
            shade,
            Color::VIOLET_50,
            Color::VIOLET_100,
            Color::VIOLET_200,
            Color::VIOLET_300,
            Color::VIOLET_400,
            Color::VIOLET_500,
            Color::VIOLET_600,
            Color::VIOLET_700,
            Color::VIOLET_800,
            Color::VIOLET_900,
            Color::VIOLET_950
        ),
        "purple" => match_shade!(
            shade,
            Color::PURPLE_50,
            Color::PURPLE_100,
            Color::PURPLE_200,
            Color::PURPLE_300,
            Color::PURPLE_400,
            Color::PURPLE_500,
            Color::PURPLE_600,
            Color::PURPLE_700,
            Color::PURPLE_800,
            Color::PURPLE_900,
            Color::PURPLE_950
        ),
        "fuchsia" => match_shade!(
            shade,
            Color::FUCHSIA_50,
            Color::FUCHSIA_100,
            Color::FUCHSIA_200,
            Color::FUCHSIA_300,
            Color::FUCHSIA_400,
            Color::FUCHSIA_500,
            Color::FUCHSIA_600,
            Color::FUCHSIA_700,
            Color::FUCHSIA_800,
            Color::FUCHSIA_900,
            Color::FUCHSIA_950
        ),
        "pink" => match_shade!(
            shade,
            Color::PINK_50,
            Color::PINK_100,
            Color::PINK_200,
            Color::PINK_300,
            Color::PINK_400,
            Color::PINK_500,
            Color::PINK_600,
            Color::PINK_700,
            Color::PINK_800,
            Color::PINK_900,
            Color::PINK_950
        ),
        "rose" => match_shade!(
            shade,
            Color::ROSE_50,
            Color::ROSE_100,
            Color::ROSE_200,
            Color::ROSE_300,
            Color::ROSE_400,
            Color::ROSE_500,
            Color::ROSE_600,
            Color::ROSE_700,
            Color::ROSE_800,
            Color::ROSE_900,
            Color::ROSE_950
        ),
        "slate" => match_shade!(
            shade,
            Color::SLATE_50,
            Color::SLATE_100,
            Color::SLATE_200,
            Color::SLATE_300,
            Color::SLATE_400,
            Color::SLATE_500,
            Color::SLATE_600,
            Color::SLATE_700,
            Color::SLATE_800,
            Color::SLATE_900,
            Color::SLATE_950
        ),
        "gray" => match_shade!(
            shade,
            Color::GRAY_50,
            Color::GRAY_100,
            Color::GRAY_200,
            Color::GRAY_300,
            Color::GRAY_400,
            Color::GRAY_500,
            Color::GRAY_600,
            Color::GRAY_700,
            Color::GRAY_800,
            Color::GRAY_900,
            Color::GRAY_950
        ),
        "zinc" => match_shade!(
            shade,
            Color::ZINC_50,
            Color::ZINC_100,
            Color::ZINC_200,
            Color::ZINC_300,
            Color::ZINC_400,
            Color::ZINC_500,
            Color::ZINC_600,
            Color::ZINC_700,
            Color::ZINC_800,
            Color::ZINC_900,
            Color::ZINC_950
        ),
        "neutral" => match_shade!(
            shade,
            Color::NEUTRAL_50,
            Color::NEUTRAL_100,
            Color::NEUTRAL_200,
            Color::NEUTRAL_300,
            Color::NEUTRAL_400,
            Color::NEUTRAL_500,
            Color::NEUTRAL_600,
            Color::NEUTRAL_700,
            Color::NEUTRAL_800,
            Color::NEUTRAL_900,
            Color::NEUTRAL_950
        ),
        "stone" => match_shade!(
            shade,
            Color::STONE_50,
            Color::STONE_100,
            Color::STONE_200,
            Color::STONE_300,
            Color::STONE_400,
            Color::STONE_500,
            Color::STONE_600,
            Color::STONE_700,
            Color::STONE_800,
            Color::STONE_900,
            Color::STONE_950
        ),
        "mauve" => match_shade!(
            shade,
            Color::MAUVE_50,
            Color::MAUVE_100,
            Color::MAUVE_200,
            Color::MAUVE_300,
            Color::MAUVE_400,
            Color::MAUVE_500,
            Color::MAUVE_600,
            Color::MAUVE_700,
            Color::MAUVE_800,
            Color::MAUVE_900,
            Color::MAUVE_950
        ),
        "olive" => match_shade!(
            shade,
            Color::OLIVE_50,
            Color::OLIVE_100,
            Color::OLIVE_200,
            Color::OLIVE_300,
            Color::OLIVE_400,
            Color::OLIVE_500,
            Color::OLIVE_600,
            Color::OLIVE_700,
            Color::OLIVE_800,
            Color::OLIVE_900,
            Color::OLIVE_950
        ),
        "mist" => match_shade!(
            shade,
            Color::MIST_50,
            Color::MIST_100,
            Color::MIST_200,
            Color::MIST_300,
            Color::MIST_400,
            Color::MIST_500,
            Color::MIST_600,
            Color::MIST_700,
            Color::MIST_800,
            Color::MIST_900,
            Color::MIST_950
        ),
        "taupe" => match_shade!(
            shade,
            Color::TAUPE_50,
            Color::TAUPE_100,
            Color::TAUPE_200,
            Color::TAUPE_300,
            Color::TAUPE_400,
            Color::TAUPE_500,
            Color::TAUPE_600,
            Color::TAUPE_700,
            Color::TAUPE_800,
            Color::TAUPE_900,
            Color::TAUPE_950
        ),
        _ => None,
    }
}

/// 解析 rounded-* 类名，返回圆角值
///
/// 支持:
/// - `rounded-none` -> 0.0
/// - `rounded-sm` -> 2.0
/// - `rounded` -> 4.0
/// - `rounded-md` -> 6.0
/// - `rounded-lg` -> 8.0
/// - `rounded-xl` -> 12.0
/// - `rounded-2xl` -> 16.0
/// - `rounded-3xl` -> 24.0
/// - `rounded-full` -> 9999.0
/// - `rounded-[8px]` -> 8.0
pub fn parse_rounded(class: &str) -> Option<f32> {
    let rest = class.strip_prefix("rounded")?;

    match rest {
        "-none" => Some(0.0),
        "-sm" => Some(2.0),
        "" => Some(4.0),
        "-md" => Some(6.0),
        "-lg" => Some(8.0),
        "-xl" => Some(12.0),
        "-2xl" => Some(16.0),
        "-3xl" => Some(24.0),
        "-full" => Some(9999.0),
        _ => {
            // rounded-[8px] 或 rounded-[8]
            let inner = rest.strip_prefix("-")?;
            if let Some(val) = extract_bracket_value(inner) {
                val.trim_end_matches("px").parse::<f32>().ok()
            } else {
                None
            }
        }
    }
}

/// 解析 font-* 类名中的字重，返回 FontWeight
///
/// 支持:
/// - `font-thin` -> Thin (100)
/// - `font-extralight` -> ExtraLight (200)
/// - `font-light` -> Light (300)
/// - `font-normal` -> Normal (400)
/// - `font-medium` -> Medium (500)
/// - `font-semibold` -> SemiBold (600)
/// - `font-bold` -> Bold (700)
/// - `font-extrabold` -> ExtraBold (800)
/// - `font-black` -> Black (900)
pub fn parse_font_weight(name: &str) -> Option<FontWeight> {
    match name {
        "thin" => Some(FontWeight::THIN),
        "extralight" => Some(FontWeight::EXTRA_LIGHT),
        "light" => Some(FontWeight::LIGHT),
        "normal" => Some(FontWeight::NORMAL),
        "medium" => Some(FontWeight::MEDIUM),
        "semibold" => Some(FontWeight::SEMI_BOLD),
        "bold" => Some(FontWeight::BOLD),
        "extrabold" => Some(FontWeight::EXTRA_BOLD),
        "black" => Some(FontWeight::BLACK),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color_channels(color: Color) -> (u8, u8, u8, u8) {
        (color.r, color.g, color.b, color.a)
    }

    #[test]
    fn parses_tailwind_colors_from_direct_matches() {
        assert_eq!(
            parse_tw_color("stone", "500").map(color_channels),
            Some(color_channels(Color::STONE_500))
        );
        assert_eq!(
            parse_color("mauve-950").map(color_channels),
            Some(color_channels(Color::MAUVE_950))
        );
        assert_eq!(
            parse_color("taupe-50").map(color_channels),
            Some(color_channels(Color::TAUPE_50))
        );
        assert_eq!(
            parse_color("mist-900").map(color_channels),
            Some(color_channels(Color::MIST_900))
        );
    }

    #[test]
    fn rejects_unknown_tailwind_colors_or_shades() {
        assert!(parse_tw_color("stone", "75").is_none());
        assert!(parse_tw_color("unknown", "500").is_none());
    }
}
