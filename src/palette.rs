use crate::model::Family;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub surface: u32,
    pub raised: u32,
    pub ink: u32,
    pub primary: u32,
    pub container: u32,
    pub on_container: u32,
    pub outline: u32,
}

impl Palette {
    pub const fn new(family: Family, dark: bool) -> Self {
        let [
            surface,
            raised,
            ink,
            primary,
            container,
            on_container,
            outline,
        ] = match (family, dark) {
            (Family::StoneGray, true) => [
                0x15181a, 0x232628, 0xe7e8ea, 0xabcbdf, 0x274656, 0xd6efff, 0x838d94,
            ],
            (Family::StoneGray, false) => [
                0xf8f9fc, 0xedeef0, 0x1d2022, 0x416071, 0xc7e7fb, 0x002331, 0x69737a,
            ],
            (Family::NightSky, true) => [
                0x151518, 0x242428, 0xf5f5f7, 0x8dc1ff, 0x1e2127, 0xf5f5f7, 0x909097,
            ],
            (Family::NightSky, false) => [
                0xffffff, 0xf5f5f7, 0x1d1d1f, 0x0069d5, 0x9ca2a9, 0x1d1d1f, 0x76767f,
            ],
        };
        Self {
            surface,
            raised,
            ink,
            primary,
            container,
            on_container,
            outline,
        }
    }

    pub fn edge(self) -> u32 {
        mix(self.surface, self.outline, 32)
    }
    pub fn muted(self) -> u32 {
        mix(self.ink, self.surface, 28)
    }
}

pub fn mix(a: u32, b: u32, blend: u32) -> u32 {
    let channel = |shift: u32| -> u32 {
        let first = (a >> shift) & 255;
        let second = (b >> shift) & 255;
        ((first * (100 - blend) + second * blend + 50) / 100) << shift
    };
    channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portal_surface_and_line_tokens() {
        assert_eq!(Palette::new(Family::StoneGray, true).surface, 0x15181a);
        assert_eq!(Palette::new(Family::NightSky, false).primary, 0x0069d5);
        assert_eq!(mix(0, 0xffffff, 32), 0x525252);
    }
}
