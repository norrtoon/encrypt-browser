//! Преобладающий цвет значка сайта: им окрашивается панель, если сайт не задал
//! `theme-color` (`site_color`). Чистый расчёт по пикселям, картинку декодирует CEF.

use std::collections::VecDeque;

/// На сколько частей делится цветовой круг.
const HUES: usize = 24;

/// Насколько каналы пикселя должны расходиться, чтобы он считался цветным, а не серым.
const MIN_CHROMA: u8 = 40;

/// Какая доля непрозрачных пикселей должна быть цветной: цветная точка на чёрном значке
/// окраски не даёт.
const MIN_SHARE: f32 = 0.1;

/// Находит преобладающий цвет значка: `rgba` — пиксели по 4 байта без умножения на
/// прозрачность. `None`, если значок бесцветный (чёрный, белый, серый) или пустой.
pub fn from_rgba(rgba: &[u8]) -> Option<String> {
    #[derive(Clone, Copy, Default)]
    struct Bin {
        weight: f32,
        rgb: [f32; 3],
    }
    let mut bins = [Bin::default(); HUES];
    let (mut opaque, mut colored) = (0u32, 0u32);
    for pixel in rgba.as_chunks::<4>().0 {
        let [r, g, b, a] = *pixel;
        if a < 128 {
            continue;
        }
        opaque += 1;
        let chroma = r.max(g).max(b) - r.min(g).min(b);
        if chroma < MIN_CHROMA {
            continue;
        }
        colored += 1;
        // Чем чище цвет, тем он заметнее: края букв и тени весят меньше.
        let weight = f32::from(chroma);
        let bin = &mut bins[hue_bin(r, g, b, chroma)];
        bin.weight += weight;
        for (sum, channel) in bin.rgb.iter_mut().zip([r, g, b]) {
            *sum += weight * f32::from(channel);
        }
    }
    if opaque == 0 || (colored as f32) < MIN_SHARE * opaque as f32 {
        return None;
    }
    // Цвет на границе двух частей делится между ними: считаем часть вместе с соседями.
    let around = |i: usize| [bins[(i + HUES - 1) % HUES], bins[i], bins[(i + 1) % HUES]];
    let weight = |i: usize| around(i).iter().map(|bin| bin.weight).sum::<f32>();
    let best = (0..HUES).max_by(|a, b| weight(*a).total_cmp(&weight(*b)))?;
    let total = weight(best);
    let channel = |c: usize| {
        let sum: f32 = around(best).iter().map(|bin| bin.rgb[c]).sum();
        (sum / total).round() as u8
    };
    Some(format!(
        "#{:02x}{:02x}{:02x}",
        channel(0),
        channel(1),
        channel(2)
    ))
}

/// Часть цветового круга, в которую попадает цвет. `chroma` не ноль.
fn hue_bin(r: u8, g: u8, b: u8, chroma: u8) -> usize {
    let (r, g, b, chroma) = (f32::from(r), f32::from(g), f32::from(b), f32::from(chroma));
    let max = r.max(g).max(b);
    let sextant = if max == r {
        ((g - b) / chroma).rem_euclid(6.0)
    } else if max == g {
        (b - r) / chroma + 2.0
    } else {
        (r - g) / chroma + 4.0
    };
    (sextant / 6.0 * HUES as f32) as usize % HUES
}

/// Сколько значков помним.
const CACHED: usize = 256;

/// Длиннее адреса (картинка внутри `data:`) не запоминаем: память дороже пересчёта.
const MAX_CACHED_URL: usize = 4096;

/// Посчитанные цвета по адресу значка: на страницах одного сайта он один. `None` внутри —
/// значок бесцветный.
#[derive(Debug, Default)]
pub struct IconColors {
    items: VecDeque<(String, Option<String>)>,
}

impl IconColors {
    pub fn get(&self, url: &str) -> Option<Option<String>> {
        self.items
            .iter()
            .find(|(known, _)| known == url)
            .map(|(_, color)| color.clone())
    }

    pub fn insert(&mut self, url: &str, color: Option<String>) {
        if url.len() > MAX_CACHED_URL {
            return;
        }
        self.items.retain(|(known, _)| known != url);
        if self.items.len() == CACHED {
            self.items.pop_front();
        }
        self.items.push_back((url.to_owned(), color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(parts: &[([u8; 4], usize)]) -> Vec<u8> {
        parts
            .iter()
            .flat_map(|(pixel, count)| pixel.repeat(*count))
            .collect()
    }

    #[test]
    fn takes_the_dominant_color() {
        // Белая буква на оранжевом круге, прозрачные углы.
        let reddit = icon(&[
            ([255, 69, 0, 255], 600),
            ([255, 255, 255, 255], 300),
            ([0, 0, 0, 0], 124),
        ]);
        assert_eq!(from_rgba(&reddit).as_deref(), Some("#ff4500"));
        // Из двух цветов — тот, которого больше.
        let two = icon(&[([0, 90, 200, 255], 60), ([220, 30, 30, 255], 40)]);
        assert_eq!(from_rgba(&two).as_deref(), Some("#005ac8"));
    }

    #[test]
    fn close_shades_count_together() {
        // Красный лежит на границе круга: оттенки по обе стороны — один цвет.
        let shades = icon(&[
            ([220, 0, 6, 255], 30),
            ([220, 6, 0, 255], 30),
            ([0, 0, 220, 255], 40),
        ]);
        assert_eq!(from_rgba(&shades).as_deref(), Some("#dc0303"));
    }

    #[test]
    fn colorless_icons_give_nothing() {
        for pixel in [
            [0, 0, 0, 255],
            [255, 255, 255, 255],
            [128, 128, 128, 255],
            [30, 35, 39, 255],
            [255, 0, 0, 60],
        ] {
            assert_eq!(from_rgba(&icon(&[(pixel, 256)])), None, "{pixel:?}");
        }
        // Цветная точка на чёрном.
        let dot = icon(&[([20, 20, 20, 255], 950), ([255, 0, 0, 255], 50)]);
        assert_eq!(from_rgba(&dot), None);
    }

    #[test]
    fn broken_data_does_not_panic() {
        for data in [
            &[][..],
            &[255][..],
            &[255, 0, 0][..],
            &[255, 0, 0, 255, 1][..],
        ] {
            from_rgba(data);
        }
    }

    #[test]
    fn remembers_a_limited_number_of_icons() {
        let mut colors = IconColors::default();
        colors.insert("a", None);
        assert_eq!(colors.get("a"), Some(None));
        assert_eq!(colors.get("b"), None);
        for i in 0..CACHED {
            colors.insert(&i.to_string(), Some("#112233".into()));
        }
        assert_eq!(colors.get("a"), None);
        assert_eq!(colors.get("0"), Some(Some("#112233".into())));
        let long = "x".repeat(MAX_CACHED_URL + 1);
        colors.insert(&long, None);
        assert_eq!(colors.get(&long), None);
    }
}
