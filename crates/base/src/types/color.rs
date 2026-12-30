use std::fmt::{Display, Formatter};
use thiserror::Error;

//    Code from [`druid`] is used here
//
//    [`druid`]: https://github.com/xi-editor/druid
//
//    Copyright [2024] [name of copyright owner]
//
//    Licensed under the Apache License, Version 2.0 (the "License");
//    you may not use this file except in compliance with the License.
//    You may obtain a copy of the License at
//
//        http://www.apache.org/licenses/LICENSE-2.0
//
//    Unless required by applicable law or agreed to in writing, software
//    distributed under the License is distributed on an "AS IS" BASIS,
//    WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
//    See the License for the specific language governing permissions and
//    limitations under the License.

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Default for Color {
    fn default() -> Self {
        Self {
            r: 0,
            g: 0,
            b: 0,
            a: 255,
        }
    }
}

impl Color {
    /// Attempt to create a color from a CSS-style hex string.
    ///
    /// This will accept strings in the following formats, *with or without*
    /// the leading `#`:
    ///
    /// - `rgb`
    /// - `rrggbbaa`
    /// - `rbg`
    /// - `raga`
    ///
    /// This method returns a [`ColorParseError`] if the color cannot be parsed.
    pub const fn from_hex_str(hex: &str) -> Result<Self, ColorParseError> {
        // can't use `map()` in a const function
        match get_4bit_hex_channels(hex) {
            Ok(channels) => Ok(color_from_4bit_hex(channels)),
            Err(e) => Err(e),
        }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 0xff }
    }
    pub const fn hex(rgb: u32) -> Self {
        let r = ((rgb >> 16) & 0xff) as u8;
        let g = ((rgb >> 8) & 0xff) as u8;
        let b = (rgb & 0xff) as u8;
        Self { r, g, b, a: 0xff }
    }

    pub fn r(mut self, r: u8) -> Self {
        self.r = r;
        self
    }
    pub fn g(mut self, g: u8) -> Self {
        self.g = g;
        self
    }
    pub fn b(mut self, b: u8) -> Self {
        self.b = b;
        self
    }
    pub fn a(mut self, a: u8) -> Self {
        self.a = a;
        self
    }
}

const fn color_from_4bit_hex(components: [u8; 8]) -> Color {
    let [r0, r1, g0, g1, b0, b1, a0, a1] = components;
    Color::rgba(r0 << 4 | r1, g0 << 4 | g1, b0 << 4 | b1, a0 << 4 | a1)
}

/// Errors that can occur when parsing a hex color.
#[derive(Error, Debug, Clone, PartialEq)]
pub enum ColorParseError {
    /// The input string has an incorrect length
    WrongSize(usize),
    /// A byte in the input string is not in one of the ranges `0..=9`,
    /// `a..=f`, or `A..=F`.
    #[allow(missing_docs)]
    NotHex { idx: usize, byte: u8 },
}

impl Display for ColorParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ColorParseError::WrongSize(size) => f.write_str(&format!("wrong size:{}", size))?,
            ColorParseError::NotHex { idx, byte } => {
                f.write_str(&format!("not hex, idx: {} , byte: {}", idx, byte))?
            }
        }
        Ok(())
    }
}

const fn hex_from_ascii_byte(b: u8) -> Result<u8, u8> {
    match b {
        b'0'..=b'9' => Ok(b - b'0'),
        b'A'..=b'F' => Ok(b - b'A' + 10),
        b'a'..=b'f' => Ok(b - b'a' + 10),
        _ => Err(b),
    }
}

const fn get_4bit_hex_channels(hex_str: &str) -> Result<[u8; 8], ColorParseError> {
    let mut four_bit_channels = match hex_str.as_bytes() {
        &[b'#', r, g, b] | &[r, g, b] => [r, r, g, g, b, b, b'f', b'f'],
        &[b'#', r, g, b, a] | &[r, g, b, a] => [r, r, g, g, b, b, a, a],
        &[b'#', r0, r1, g0, g1, b0, b1] | &[r0, r1, g0, g1, b0, b1] => {
            [r0, r1, g0, g1, b0, b1, b'f', b'f']
        }
        &[b'#', r0, r1, g0, g1, b0, b1, a0, a1] | &[r0, r1, g0, g1, b0, b1, a0, a1] => {
            [r0, r1, g0, g1, b0, b1, a0, a1]
        }
        other => return Err(ColorParseError::WrongSize(other.len())),
    };

    // convert to hex in-place
    // this is written without a for loop to satisfy `const`
    let mut i = 0;
    while i < four_bit_channels.len() {
        let ascii = four_bit_channels[i];
        let as_hex = match hex_from_ascii_byte(ascii) {
            Ok(hex) => hex,
            Err(byte) => return Err(ColorParseError::NotHex { idx: i, byte }),
        };
        four_bit_channels[i] = as_hex;
        i += 1;
    }
    Ok(four_bit_channels)
}

pub type Palette = [Color; 11];
pub const TAILWIND_STEPS: [u16; 11] = [50, 100, 200, 300, 400, 500, 600, 700, 800, 900, 950];

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const BLACK: Color = Color::rgb(0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);

    // ========================================================================
    // Red
    // ========================================================================
    pub const RED_50: Color = Color::rgb(254, 242, 242);
    pub const RED_100: Color = Color::rgb(255, 226, 226);
    pub const RED_200: Color = Color::rgb(255, 201, 201);
    pub const RED_300: Color = Color::rgb(255, 162, 162);
    pub const RED_400: Color = Color::rgb(255, 100, 103);
    pub const RED_500: Color = Color::rgb(251, 44, 54);
    pub const RED_600: Color = Color::rgb(231, 0, 11);
    pub const RED_700: Color = Color::rgb(193, 0, 7);
    pub const RED_800: Color = Color::rgb(159, 7, 18);
    pub const RED_900: Color = Color::rgb(130, 24, 26);
    pub const RED_950: Color = Color::rgb(70, 8, 9);

    // ========================================================================
    // Orange
    // ========================================================================
    pub const ORANGE_50: Color = Color::rgb(255, 247, 237);
    pub const ORANGE_100: Color = Color::rgb(255, 237, 212);
    pub const ORANGE_200: Color = Color::rgb(255, 214, 167);
    pub const ORANGE_300: Color = Color::rgb(255, 184, 106);
    pub const ORANGE_400: Color = Color::rgb(255, 137, 4);
    pub const ORANGE_500: Color = Color::rgb(255, 105, 0);
    pub const ORANGE_600: Color = Color::rgb(245, 73, 0);
    pub const ORANGE_700: Color = Color::rgb(202, 53, 0);
    pub const ORANGE_800: Color = Color::rgb(159, 45, 0);
    pub const ORANGE_900: Color = Color::rgb(126, 42, 12);
    pub const ORANGE_950: Color = Color::rgb(68, 19, 6);

    // ========================================================================
    // Amber
    // ========================================================================
    pub const AMBER_50: Color = Color::rgb(255, 251, 235);
    pub const AMBER_100: Color = Color::rgb(254, 243, 198);
    pub const AMBER_200: Color = Color::rgb(254, 230, 133);
    pub const AMBER_300: Color = Color::rgb(255, 210, 48);
    pub const AMBER_400: Color = Color::rgb(255, 185, 0);
    pub const AMBER_500: Color = Color::rgb(254, 154, 0);
    pub const AMBER_600: Color = Color::rgb(225, 113, 0);
    pub const AMBER_700: Color = Color::rgb(187, 77, 0);
    pub const AMBER_800: Color = Color::rgb(151, 60, 0);
    pub const AMBER_900: Color = Color::rgb(123, 51, 6);
    pub const AMBER_950: Color = Color::rgb(70, 25, 1);

    // ========================================================================
    // Yellow
    // ========================================================================
    pub const YELLOW_50: Color = Color::rgb(254, 252, 232);
    pub const YELLOW_100: Color = Color::rgb(254, 249, 194);
    pub const YELLOW_200: Color = Color::rgb(255, 240, 133);
    pub const YELLOW_300: Color = Color::rgb(255, 223, 32);
    pub const YELLOW_400: Color = Color::rgb(253, 199, 0);
    pub const YELLOW_500: Color = Color::rgb(240, 177, 0);
    pub const YELLOW_600: Color = Color::rgb(208, 135, 0);
    pub const YELLOW_700: Color = Color::rgb(166, 95, 0);
    pub const YELLOW_800: Color = Color::rgb(137, 75, 0);
    pub const YELLOW_900: Color = Color::rgb(115, 62, 10);
    pub const YELLOW_950: Color = Color::rgb(67, 32, 4);

    // ========================================================================
    // Lime
    // ========================================================================
    pub const LIME_50: Color = Color::rgb(247, 254, 231);
    pub const LIME_100: Color = Color::rgb(236, 252, 202);
    pub const LIME_200: Color = Color::rgb(216, 249, 153);
    pub const LIME_300: Color = Color::rgb(187, 244, 81);
    pub const LIME_400: Color = Color::rgb(154, 230, 0);
    pub const LIME_500: Color = Color::rgb(124, 207, 0);
    pub const LIME_600: Color = Color::rgb(94, 165, 0);
    pub const LIME_700: Color = Color::rgb(73, 125, 0);
    pub const LIME_800: Color = Color::rgb(60, 99, 0);
    pub const LIME_900: Color = Color::rgb(53, 83, 14);
    pub const LIME_950: Color = Color::rgb(25, 46, 3);

    // ========================================================================
    // Green
    // ========================================================================
    pub const GREEN_50: Color = Color::rgb(240, 253, 244);
    pub const GREEN_100: Color = Color::rgb(220, 252, 231);
    pub const GREEN_200: Color = Color::rgb(185, 248, 207);
    pub const GREEN_300: Color = Color::rgb(123, 241, 168);
    pub const GREEN_400: Color = Color::rgb(5, 223, 114);
    pub const GREEN_500: Color = Color::rgb(0, 201, 80);
    pub const GREEN_600: Color = Color::rgb(0, 166, 62);
    pub const GREEN_700: Color = Color::rgb(0, 130, 54);
    pub const GREEN_800: Color = Color::rgb(1, 102, 48);
    pub const GREEN_900: Color = Color::rgb(13, 84, 43);
    pub const GREEN_950: Color = Color::rgb(3, 46, 21);

    // ========================================================================
    // Emerald
    // ========================================================================
    pub const EMERALD_50: Color = Color::rgb(236, 253, 245);
    pub const EMERALD_100: Color = Color::rgb(208, 250, 229);
    pub const EMERALD_200: Color = Color::rgb(164, 244, 207);
    pub const EMERALD_300: Color = Color::rgb(94, 233, 181);
    pub const EMERALD_400: Color = Color::rgb(0, 212, 146);
    pub const EMERALD_500: Color = Color::rgb(0, 188, 125);
    pub const EMERALD_600: Color = Color::rgb(0, 153, 102);
    pub const EMERALD_700: Color = Color::rgb(0, 122, 85);
    pub const EMERALD_800: Color = Color::rgb(0, 96, 69);
    pub const EMERALD_900: Color = Color::rgb(0, 79, 59);
    pub const EMERALD_950: Color = Color::rgb(0, 44, 34);

    // ========================================================================
    // Teal
    // ========================================================================
    pub const TEAL_50: Color = Color::rgb(240, 253, 250);
    pub const TEAL_100: Color = Color::rgb(203, 251, 241);
    pub const TEAL_200: Color = Color::rgb(150, 247, 228);
    pub const TEAL_300: Color = Color::rgb(70, 236, 213);
    pub const TEAL_400: Color = Color::rgb(0, 213, 190);
    pub const TEAL_500: Color = Color::rgb(0, 187, 167);
    pub const TEAL_600: Color = Color::rgb(0, 150, 137);
    pub const TEAL_700: Color = Color::rgb(0, 120, 111);
    pub const TEAL_800: Color = Color::rgb(0, 95, 90);
    pub const TEAL_900: Color = Color::rgb(11, 79, 74);
    pub const TEAL_950: Color = Color::rgb(2, 47, 46);

    // ========================================================================
    // Cyan
    // ========================================================================
    pub const CYAN_50: Color = Color::rgb(236, 254, 255);
    pub const CYAN_100: Color = Color::rgb(206, 250, 254);
    pub const CYAN_200: Color = Color::rgb(162, 244, 253);
    pub const CYAN_300: Color = Color::rgb(83, 234, 253);
    pub const CYAN_400: Color = Color::rgb(0, 211, 242);
    pub const CYAN_500: Color = Color::rgb(0, 184, 219);
    pub const CYAN_600: Color = Color::rgb(0, 146, 184);
    pub const CYAN_700: Color = Color::rgb(0, 117, 149);
    pub const CYAN_800: Color = Color::rgb(0, 95, 120);
    pub const CYAN_900: Color = Color::rgb(16, 78, 100);
    pub const CYAN_950: Color = Color::rgb(5, 51, 69);

    // ========================================================================
    // Sky
    // ========================================================================
    pub const SKY_50: Color = Color::rgb(240, 249, 255);
    pub const SKY_100: Color = Color::rgb(223, 242, 254);
    pub const SKY_200: Color = Color::rgb(184, 230, 254);
    pub const SKY_300: Color = Color::rgb(116, 212, 255);
    pub const SKY_400: Color = Color::rgb(0, 188, 255);
    pub const SKY_500: Color = Color::rgb(0, 166, 244);
    pub const SKY_600: Color = Color::rgb(0, 132, 209);
    pub const SKY_700: Color = Color::rgb(0, 105, 168);
    pub const SKY_800: Color = Color::rgb(0, 89, 138);
    pub const SKY_900: Color = Color::rgb(2, 74, 112);
    pub const SKY_950: Color = Color::rgb(5, 47, 74);

    // ========================================================================
    // Blue
    // ========================================================================
    pub const BLUE_50: Color = Color::rgb(239, 246, 255);
    pub const BLUE_100: Color = Color::rgb(219, 234, 254);
    pub const BLUE_200: Color = Color::rgb(190, 219, 255);
    pub const BLUE_300: Color = Color::rgb(142, 197, 255);
    pub const BLUE_400: Color = Color::rgb(81, 162, 255);
    pub const BLUE_500: Color = Color::rgb(43, 127, 255);
    pub const BLUE_600: Color = Color::rgb(21, 93, 252);
    pub const BLUE_700: Color = Color::rgb(20, 71, 230);
    pub const BLUE_800: Color = Color::rgb(25, 60, 184);
    pub const BLUE_900: Color = Color::rgb(28, 57, 142);
    pub const BLUE_950: Color = Color::rgb(22, 36, 86);

    // ========================================================================
    // Indigo
    // ========================================================================
    pub const INDIGO_50: Color = Color::rgb(238, 242, 255);
    pub const INDIGO_100: Color = Color::rgb(224, 231, 255);
    pub const INDIGO_200: Color = Color::rgb(198, 210, 255);
    pub const INDIGO_300: Color = Color::rgb(163, 179, 255);
    pub const INDIGO_400: Color = Color::rgb(124, 134, 255);
    pub const INDIGO_500: Color = Color::rgb(97, 95, 255);
    pub const INDIGO_600: Color = Color::rgb(79, 57, 246);
    pub const INDIGO_700: Color = Color::rgb(67, 45, 215);
    pub const INDIGO_800: Color = Color::rgb(55, 42, 172);
    pub const INDIGO_900: Color = Color::rgb(49, 44, 133);
    pub const INDIGO_950: Color = Color::rgb(30, 26, 77);

    // ========================================================================
    // Violet
    // ========================================================================
    pub const VIOLET_50: Color = Color::rgb(245, 243, 255);
    pub const VIOLET_100: Color = Color::rgb(237, 233, 254);
    pub const VIOLET_200: Color = Color::rgb(221, 214, 255);
    pub const VIOLET_300: Color = Color::rgb(196, 180, 255);
    pub const VIOLET_400: Color = Color::rgb(166, 132, 255);
    pub const VIOLET_500: Color = Color::rgb(142, 81, 255);
    pub const VIOLET_600: Color = Color::rgb(127, 34, 254);
    pub const VIOLET_700: Color = Color::rgb(112, 8, 231);
    pub const VIOLET_800: Color = Color::rgb(93, 14, 192);
    pub const VIOLET_900: Color = Color::rgb(77, 23, 154);
    pub const VIOLET_950: Color = Color::rgb(47, 13, 104);

    // ========================================================================
    // Purple
    // ========================================================================
    pub const PURPLE_50: Color = Color::rgb(250, 245, 255);
    pub const PURPLE_100: Color = Color::rgb(243, 232, 255);
    pub const PURPLE_200: Color = Color::rgb(233, 212, 255);
    pub const PURPLE_300: Color = Color::rgb(218, 178, 255);
    pub const PURPLE_400: Color = Color::rgb(194, 122, 255);
    pub const PURPLE_500: Color = Color::rgb(173, 70, 255);
    pub const PURPLE_600: Color = Color::rgb(152, 16, 250);
    pub const PURPLE_700: Color = Color::rgb(130, 0, 219);
    pub const PURPLE_800: Color = Color::rgb(110, 17, 176);
    pub const PURPLE_900: Color = Color::rgb(89, 22, 139);
    pub const PURPLE_950: Color = Color::rgb(60, 3, 102);

    // ========================================================================
    // Fuchsia
    // ========================================================================
    pub const FUCHSIA_50: Color = Color::rgb(253, 244, 255);
    pub const FUCHSIA_100: Color = Color::rgb(250, 232, 255);
    pub const FUCHSIA_200: Color = Color::rgb(246, 207, 255);
    pub const FUCHSIA_300: Color = Color::rgb(244, 168, 255);
    pub const FUCHSIA_400: Color = Color::rgb(237, 106, 255);
    pub const FUCHSIA_500: Color = Color::rgb(225, 42, 251);
    pub const FUCHSIA_600: Color = Color::rgb(200, 0, 222);
    pub const FUCHSIA_700: Color = Color::rgb(168, 0, 183);
    pub const FUCHSIA_800: Color = Color::rgb(138, 1, 148);
    pub const FUCHSIA_900: Color = Color::rgb(114, 19, 120);
    pub const FUCHSIA_950: Color = Color::rgb(75, 0, 79);

    // ========================================================================
    // Pink
    // ========================================================================
    pub const PINK_50: Color = Color::rgb(253, 242, 248);
    pub const PINK_100: Color = Color::rgb(252, 231, 243);
    pub const PINK_200: Color = Color::rgb(252, 206, 232);
    pub const PINK_300: Color = Color::rgb(253, 165, 213);
    pub const PINK_400: Color = Color::rgb(251, 100, 182);
    pub const PINK_500: Color = Color::rgb(246, 51, 154);
    pub const PINK_600: Color = Color::rgb(230, 0, 118);
    pub const PINK_700: Color = Color::rgb(198, 0, 92);
    pub const PINK_800: Color = Color::rgb(163, 0, 76);
    pub const PINK_900: Color = Color::rgb(134, 16, 67);
    pub const PINK_950: Color = Color::rgb(81, 4, 36);

    // ========================================================================
    // Rose
    // ========================================================================
    pub const ROSE_50: Color = Color::rgb(255, 241, 242);
    pub const ROSE_100: Color = Color::rgb(255, 228, 230);
    pub const ROSE_200: Color = Color::rgb(255, 204, 211);
    pub const ROSE_300: Color = Color::rgb(255, 161, 173);
    pub const ROSE_400: Color = Color::rgb(255, 99, 126);
    pub const ROSE_500: Color = Color::rgb(255, 32, 86);
    pub const ROSE_600: Color = Color::rgb(236, 0, 63);
    pub const ROSE_700: Color = Color::rgb(199, 0, 54);
    pub const ROSE_800: Color = Color::rgb(165, 0, 54);
    pub const ROSE_900: Color = Color::rgb(139, 8, 54);
    pub const ROSE_950: Color = Color::rgb(77, 2, 24);

    // ========================================================================
    // Slate
    // ========================================================================
    pub const SLATE_50: Color = Color::rgb(248, 250, 252);
    pub const SLATE_100: Color = Color::rgb(241, 245, 249);
    pub const SLATE_200: Color = Color::rgb(226, 232, 240);
    pub const SLATE_300: Color = Color::rgb(202, 213, 226);
    pub const SLATE_400: Color = Color::rgb(144, 161, 185);
    pub const SLATE_500: Color = Color::rgb(98, 116, 142);
    pub const SLATE_600: Color = Color::rgb(69, 85, 108);
    pub const SLATE_700: Color = Color::rgb(49, 65, 88);
    pub const SLATE_800: Color = Color::rgb(29, 41, 61);
    pub const SLATE_900: Color = Color::rgb(15, 23, 43);
    pub const SLATE_950: Color = Color::rgb(2, 6, 24);

    // ========================================================================
    // Gray
    // ========================================================================
    pub const GRAY_50: Color = Color::rgb(249, 250, 251);
    pub const GRAY_100: Color = Color::rgb(243, 244, 246);
    pub const GRAY_200: Color = Color::rgb(229, 231, 235);
    pub const GRAY_300: Color = Color::rgb(209, 213, 220);
    pub const GRAY_400: Color = Color::rgb(153, 161, 175);
    pub const GRAY_500: Color = Color::rgb(106, 114, 130);
    pub const GRAY_600: Color = Color::rgb(74, 85, 101);
    pub const GRAY_700: Color = Color::rgb(54, 65, 83);
    pub const GRAY_800: Color = Color::rgb(30, 41, 57);
    pub const GRAY_900: Color = Color::rgb(16, 24, 40);
    pub const GRAY_950: Color = Color::rgb(3, 7, 18);

    // ========================================================================
    // Zinc
    // ========================================================================
    pub const ZINC_50: Color = Color::rgb(250, 250, 250);
    pub const ZINC_100: Color = Color::rgb(244, 244, 245);
    pub const ZINC_200: Color = Color::rgb(228, 228, 231);
    pub const ZINC_300: Color = Color::rgb(212, 212, 216);
    pub const ZINC_400: Color = Color::rgb(159, 159, 169);
    pub const ZINC_500: Color = Color::rgb(113, 113, 123);
    pub const ZINC_600: Color = Color::rgb(82, 82, 92);
    pub const ZINC_700: Color = Color::rgb(63, 63, 70);
    pub const ZINC_800: Color = Color::rgb(39, 39, 42);
    pub const ZINC_900: Color = Color::rgb(24, 24, 27);
    pub const ZINC_950: Color = Color::rgb(9, 9, 11);

    // ========================================================================
    // Neutral
    // ========================================================================
    pub const NEUTRAL_50: Color = Color::rgb(250, 250, 250);
    pub const NEUTRAL_100: Color = Color::rgb(245, 245, 245);
    pub const NEUTRAL_200: Color = Color::rgb(229, 229, 229);
    pub const NEUTRAL_300: Color = Color::rgb(212, 212, 212);
    pub const NEUTRAL_400: Color = Color::rgb(161, 161, 161);
    pub const NEUTRAL_500: Color = Color::rgb(115, 115, 115);
    pub const NEUTRAL_600: Color = Color::rgb(82, 82, 82);
    pub const NEUTRAL_700: Color = Color::rgb(64, 64, 64);
    pub const NEUTRAL_800: Color = Color::rgb(38, 38, 38);
    pub const NEUTRAL_900: Color = Color::rgb(23, 23, 23);
    pub const NEUTRAL_950: Color = Color::rgb(10, 10, 10);

    // ========================================================================
    // Stone
    // ========================================================================
    pub const STONE_50: Color = Color::rgb(250, 250, 249);
    pub const STONE_100: Color = Color::rgb(245, 245, 244);
    pub const STONE_200: Color = Color::rgb(231, 229, 228);
    pub const STONE_300: Color = Color::rgb(214, 211, 209);
    pub const STONE_400: Color = Color::rgb(166, 160, 155);
    pub const STONE_500: Color = Color::rgb(121, 113, 107);
    pub const STONE_600: Color = Color::rgb(87, 83, 77);
    pub const STONE_700: Color = Color::rgb(68, 64, 59);
    pub const STONE_800: Color = Color::rgb(41, 37, 36);
    pub const STONE_900: Color = Color::rgb(28, 25, 23);
    pub const STONE_950: Color = Color::rgb(12, 10, 9);

    // ========================================================================
    // Mauve
    // ========================================================================
    pub const MAUVE_50: Color = Color::rgb(250, 250, 250);
    pub const MAUVE_100: Color = Color::rgb(243, 241, 243);
    pub const MAUVE_200: Color = Color::rgb(231, 228, 231);
    pub const MAUVE_300: Color = Color::rgb(215, 208, 215);
    pub const MAUVE_400: Color = Color::rgb(168, 158, 169);
    pub const MAUVE_500: Color = Color::rgb(121, 105, 123);
    pub const MAUVE_600: Color = Color::rgb(89, 76, 91);
    pub const MAUVE_700: Color = Color::rgb(70, 57, 71);
    pub const MAUVE_800: Color = Color::rgb(42, 33, 44);
    pub const MAUVE_900: Color = Color::rgb(29, 22, 30);
    pub const MAUVE_950: Color = Color::rgb(12, 9, 12);

    // ========================================================================
    // Olive
    // ========================================================================
    pub const OLIVE_50: Color = Color::rgb(251, 251, 249);
    pub const OLIVE_100: Color = Color::rgb(244, 244, 240);
    pub const OLIVE_200: Color = Color::rgb(232, 232, 227);
    pub const OLIVE_300: Color = Color::rgb(216, 216, 208);
    pub const OLIVE_400: Color = Color::rgb(171, 171, 156);
    pub const OLIVE_500: Color = Color::rgb(124, 124, 103);
    pub const OLIVE_600: Color = Color::rgb(91, 91, 75);
    pub const OLIVE_700: Color = Color::rgb(71, 71, 57);
    pub const OLIVE_800: Color = Color::rgb(43, 43, 34);
    pub const OLIVE_900: Color = Color::rgb(29, 29, 22);
    pub const OLIVE_950: Color = Color::rgb(12, 12, 9);

    // ========================================================================
    // Mist
    // ========================================================================
    pub const MIST_50: Color = Color::rgb(249, 251, 251);
    pub const MIST_100: Color = Color::rgb(241, 243, 243);
    pub const MIST_200: Color = Color::rgb(227, 231, 232);
    pub const MIST_300: Color = Color::rgb(208, 214, 216);
    pub const MIST_400: Color = Color::rgb(156, 168, 171);
    pub const MIST_500: Color = Color::rgb(103, 120, 124);
    pub const MIST_600: Color = Color::rgb(75, 88, 91);
    pub const MIST_700: Color = Color::rgb(57, 68, 71);
    pub const MIST_800: Color = Color::rgb(34, 41, 43);
    pub const MIST_900: Color = Color::rgb(22, 27, 29);
    pub const MIST_950: Color = Color::rgb(9, 11, 12);

    // ========================================================================
    // Taupe
    // ========================================================================
    pub const TAUPE_50: Color = Color::rgb(251, 250, 249);
    pub const TAUPE_100: Color = Color::rgb(243, 241, 241);
    pub const TAUPE_200: Color = Color::rgb(232, 228, 227);
    pub const TAUPE_300: Color = Color::rgb(216, 210, 208);
    pub const TAUPE_400: Color = Color::rgb(171, 160, 156);
    pub const TAUPE_500: Color = Color::rgb(124, 109, 103);
    pub const TAUPE_600: Color = Color::rgb(91, 79, 75);
    pub const TAUPE_700: Color = Color::rgb(71, 60, 57);
    pub const TAUPE_800: Color = Color::rgb(43, 36, 34);
    pub const TAUPE_900: Color = Color::rgb(29, 24, 22);
    pub const TAUPE_950: Color = Color::rgb(12, 10, 9);
}

pub const RED: Palette = [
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
    Color::RED_950,
];
pub const ORANGE: Palette = [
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
    Color::ORANGE_950,
];
pub const AMBER: Palette = [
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
    Color::AMBER_950,
];
pub const YELLOW: Palette = [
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
    Color::YELLOW_950,
];
pub const LIME: Palette = [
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
    Color::LIME_950,
];
pub const GREEN: Palette = [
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
    Color::GREEN_950,
];
pub const EMERALD: Palette = [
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
    Color::EMERALD_950,
];
pub const TEAL: Palette = [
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
    Color::TEAL_950,
];
pub const CYAN: Palette = [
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
    Color::CYAN_950,
];
pub const SKY: Palette = [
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
    Color::SKY_950,
];
pub const BLUE: Palette = [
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
    Color::BLUE_950,
];
pub const INDIGO: Palette = [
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
    Color::INDIGO_950,
];
pub const VIOLET: Palette = [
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
    Color::VIOLET_950,
];
pub const PURPLE: Palette = [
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
    Color::PURPLE_950,
];
pub const FUCHSIA: Palette = [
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
    Color::FUCHSIA_950,
];
pub const PINK: Palette = [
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
    Color::PINK_950,
];
pub const ROSE: Palette = [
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
    Color::ROSE_950,
];
pub const SLATE: Palette = [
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
    Color::SLATE_950,
];
pub const GRAY: Palette = [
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
    Color::GRAY_950,
];
pub const ZINC: Palette = [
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
    Color::ZINC_950,
];
pub const NEUTRAL: Palette = [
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
    Color::NEUTRAL_950,
];
pub const STONE: Palette = [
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
    Color::STONE_950,
];
pub const MAUVE: Palette = [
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
    Color::MAUVE_950,
];
pub const OLIVE: Palette = [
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
    Color::OLIVE_950,
];
pub const MIST: Palette = [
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
    Color::MIST_950,
];
pub const TAUPE: Palette = [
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
    Color::TAUPE_950,
];

pub const TAILWIND_PALETTES: &[(&str, Palette)] = &[
    ("red", RED),
    ("orange", ORANGE),
    ("amber", AMBER),
    ("yellow", YELLOW),
    ("lime", LIME),
    ("green", GREEN),
    ("emerald", EMERALD),
    ("teal", TEAL),
    ("cyan", CYAN),
    ("sky", SKY),
    ("blue", BLUE),
    ("indigo", INDIGO),
    ("violet", VIOLET),
    ("purple", PURPLE),
    ("fuchsia", FUCHSIA),
    ("pink", PINK),
    ("rose", ROSE),
    ("slate", SLATE),
    ("gray", GRAY),
    ("zinc", ZINC),
    ("neutral", NEUTRAL),
    ("stone", STONE),
    ("mauve", MAUVE),
    ("olive", OLIVE),
    ("mist", MIST),
    ("taupe", TAUPE),
];
