use unicode_segmentation::GraphemeCursor;
use unicode_width::UnicodeWidthChar;

/// The number of columns a single code point occupies, or `None` for
/// controls. Zero-width code points only ever attach to a previous cell.
pub fn char_width(c: char) -> Option<u8> {
    let code = u32::from(c);
    if code < 0x20 || (0x7f..0xa0).contains(&code) {
        return None;
    }
    if code < 0x300 {
        return Some(1);
    }
    if is_regional_indicator(c) {
        return Some(2);
    }
    if is_hangul_vowel_or_trailing(c) {
        return Some(1);
    }
    let width = c.width().map_or(1, |w| w.min(2) as u8);
    // Where unicode-width disagrees with East Asian Width and general category.
    Some(match (width, code) {
        (0, 0x302e..=0x302f | 0x3164 | 0x16ff0..=0x16ff1) => 2,
        (1, 0x2d7f) => 0,
        _ => width,
    })
}

/// Whether `c` leaves a cluster's width alone when it joins one.
pub fn zero_width_in_cluster(c: char) -> bool {
    is_hangul_vowel_or_trailing(c) || (!is_emoji_modifier(c) && char_width(c) == Some(0))
}

/// Whether `c` has the `Extended_Pictographic` property, which is what lets
/// a ZWJ join it to a following pictograph.
pub fn is_extended_pictographic(c: char) -> bool {
    let mut text = [0; 12];
    let mut len = c.encode_utf8(&mut text).len();
    len += '\u{200d}'.encode_utf8(&mut text[len..]).len();
    let boundary = len;
    len += '\u{1f600}'.encode_utf8(&mut text[len..]).len();
    let text = std::str::from_utf8(&text[..len]).unwrap_or_default();
    let mut cursor = GraphemeCursor::new(boundary, text.len(), true);
    cursor.is_boundary(text, 0) == Ok(false)
}

pub fn is_regional_indicator(c: char) -> bool {
    ('\u{1f1e6}'..='\u{1f1ff}').contains(&c)
}

pub fn is_emoji_modifier(c: char) -> bool {
    ('\u{1f3fb}'..='\u{1f3ff}').contains(&c)
}

fn is_hangul_vowel_or_trailing(c: char) -> bool {
    matches!(u32::from(c), 0x1160..=0x11ff | 0xd7b0..=0xd7ff)
}

pub const VS15: char = '\u{fe0e}';
pub const VS16: char = '\u{fe0f}';

/// How a code point joining a cluster changes the cluster's width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidthEffect {
    /// The code point is not valid here and is dropped.
    Ignore,
    Unchanged,
    Wide,
    Narrow,
}

pub fn width_effect(previous: char, c: char) -> WidthEffect {
    if c == VS15 || c == VS16 {
        if !is_emoji_variation_base(previous) {
            return WidthEffect::Ignore;
        }
        return if c == VS16 { WidthEffect::Wide } else { WidthEffect::Narrow };
    }
    if zero_width_in_cluster(c) { WidthEffect::Unchanged } else { WidthEffect::Wide }
}

/// Whether `next` starts a new grapheme cluster after `cluster`.
pub fn is_cluster_boundary(cluster: &str, next: char) -> bool {
    let Some(last) = cluster.chars().next_back() else { return true };
    if u32::from(last) < 0x300 && u32::from(next) < 0x300 {
        return true;
    }
    if is_emoji_modifier(next) {
        return !is_extended_pictographic(last) && !is_prepend(last);
    }
    let mut text: String = cluster.chars().map(without_control).collect();
    let end = text.len();
    text.push(without_control(next));
    boundary_at(&text, end)
}

fn boundary_at(text: &str, at: usize) -> bool {
    GraphemeCursor::new(at, text.len(), true).is_boundary(text, 0).unwrap_or(true)
}

pub fn is_prepend(c: char) -> bool {
    let mut text = String::from(c);
    let end = text.len();
    text.push('x');
    !boundary_at(&text, end)
}

/// Format characters that segmentation calls controls break nothing here:
/// real controls never reach a cell.
fn without_control(c: char) -> char {
    let is_control = matches!(u32::from(c),
        0xad | 0x61c | 0x180e | 0x200b | 0x200e..=0x200f | 0x2028..=0x202e | 0x2060..=0x206f | 0xfeff
        | 0xfff0..=0xfffb | 0x13430..=0x1343f | 0x1bca0..=0x1bca3 | 0x1d173..=0x1d17a | 0xe0000..=0xe001f
        | 0xe0080..=0xe00ff | 0xe01f0..=0xe0fff);
    if is_control { 'x' } else { c }
}

/// Width of a complete cluster, as printing it cell by cell would give.
pub fn cluster_width(cluster: &str) -> u8 {
    let mut chars = cluster.chars();
    let Some(first) = chars.next() else { return 0 };
    let mut width = char_width(first).unwrap_or(1).max(1);
    let mut previous = first;
    for c in chars {
        match width_effect(previous, c) {
            WidthEffect::Ignore => continue,
            WidthEffect::Wide => width = 2,
            WidthEffect::Narrow => width = 1,
            WidthEffect::Unchanged => {}
        }
        previous = c;
    }
    width
}

const EMOJI_VARIATION_BASES: &[(u32, u32)] = &[
    (0x23, 0x23),
    (0x2a, 0x2a),
    (0x30, 0x39),
    (0xa9, 0xa9),
    (0xae, 0xae),
    (0x203c, 0x203c),
    (0x2049, 0x2049),
    (0x2122, 0x2122),
    (0x2139, 0x2139),
    (0x2194, 0x2199),
    (0x21a9, 0x21aa),
    (0x231a, 0x231b),
    (0x2328, 0x2328),
    (0x23cf, 0x23cf),
    (0x23e9, 0x23f3),
    (0x23f8, 0x23fa),
    (0x24c2, 0x24c2),
    (0x25aa, 0x25ab),
    (0x25b6, 0x25b6),
    (0x25c0, 0x25c0),
    (0x25fb, 0x25fe),
    (0x2600, 0x2604),
    (0x260e, 0x260e),
    (0x2611, 0x2611),
    (0x2614, 0x2615),
    (0x2618, 0x2618),
    (0x261d, 0x261d),
    (0x2620, 0x2620),
    (0x2622, 0x2623),
    (0x2626, 0x2626),
    (0x262a, 0x262a),
    (0x262e, 0x262f),
    (0x2638, 0x263a),
    (0x2640, 0x2640),
    (0x2642, 0x2642),
    (0x2648, 0x2653),
    (0x265f, 0x2660),
    (0x2663, 0x2663),
    (0x2665, 0x2666),
    (0x2668, 0x2668),
    (0x267b, 0x267b),
    (0x267e, 0x267f),
    (0x2692, 0x2697),
    (0x2699, 0x2699),
    (0x269b, 0x269c),
    (0x26a0, 0x26a1),
    (0x26a7, 0x26a7),
    (0x26aa, 0x26ab),
    (0x26b0, 0x26b1),
    (0x26bd, 0x26be),
    (0x26c4, 0x26c5),
    (0x26c8, 0x26c8),
    (0x26ce, 0x26cf),
    (0x26d1, 0x26d1),
    (0x26d3, 0x26d4),
    (0x26e9, 0x26ea),
    (0x26f0, 0x26f5),
    (0x26f7, 0x26fa),
    (0x26fd, 0x26fd),
    (0x2702, 0x2702),
    (0x2705, 0x2705),
    (0x2708, 0x270d),
    (0x270f, 0x270f),
    (0x2712, 0x2712),
    (0x2714, 0x2714),
    (0x2716, 0x2716),
    (0x271d, 0x271d),
    (0x2721, 0x2721),
    (0x2728, 0x2728),
    (0x2733, 0x2734),
    (0x2744, 0x2744),
    (0x2747, 0x2747),
    (0x274c, 0x274c),
    (0x274e, 0x274e),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2763, 0x2764),
    (0x2795, 0x2797),
    (0x27a1, 0x27a1),
    (0x27b0, 0x27b0),
    (0x27bf, 0x27bf),
    (0x2934, 0x2935),
    (0x2b05, 0x2b07),
    (0x2b1b, 0x2b1c),
    (0x2b50, 0x2b50),
    (0x2b55, 0x2b55),
    (0x3030, 0x3030),
    (0x303d, 0x303d),
    (0x3297, 0x3297),
    (0x3299, 0x3299),
    (0x1f004, 0x1f004),
    (0x1f170, 0x1f171),
    (0x1f17e, 0x1f17f),
    (0x1f202, 0x1f202),
    (0x1f21a, 0x1f21a),
    (0x1f22f, 0x1f22f),
    (0x1f237, 0x1f237),
    (0x1f30d, 0x1f30f),
    (0x1f315, 0x1f315),
    (0x1f31c, 0x1f31c),
    (0x1f321, 0x1f321),
    (0x1f324, 0x1f32c),
    (0x1f336, 0x1f336),
    (0x1f378, 0x1f378),
    (0x1f37d, 0x1f37d),
    (0x1f393, 0x1f393),
    (0x1f396, 0x1f397),
    (0x1f399, 0x1f39b),
    (0x1f39e, 0x1f39f),
    (0x1f3a7, 0x1f3a7),
    (0x1f3ac, 0x1f3ae),
    (0x1f3c2, 0x1f3c2),
    (0x1f3c4, 0x1f3c4),
    (0x1f3c6, 0x1f3c6),
    (0x1f3ca, 0x1f3ce),
    (0x1f3d4, 0x1f3e0),
    (0x1f3ed, 0x1f3ed),
    (0x1f3f3, 0x1f3f3),
    (0x1f3f5, 0x1f3f5),
    (0x1f3f7, 0x1f3f7),
    (0x1f408, 0x1f408),
    (0x1f415, 0x1f415),
    (0x1f41f, 0x1f41f),
    (0x1f426, 0x1f426),
    (0x1f43f, 0x1f43f),
    (0x1f441, 0x1f442),
    (0x1f446, 0x1f449),
    (0x1f44d, 0x1f44e),
    (0x1f453, 0x1f453),
    (0x1f46a, 0x1f46a),
    (0x1f47d, 0x1f47d),
    (0x1f4a3, 0x1f4a3),
    (0x1f4b0, 0x1f4b0),
    (0x1f4b3, 0x1f4b3),
    (0x1f4bb, 0x1f4bb),
    (0x1f4bf, 0x1f4bf),
    (0x1f4cb, 0x1f4cb),
    (0x1f4da, 0x1f4da),
    (0x1f4df, 0x1f4df),
    (0x1f4e4, 0x1f4e6),
    (0x1f4ea, 0x1f4ed),
    (0x1f4f7, 0x1f4f7),
    (0x1f4f9, 0x1f4fb),
    (0x1f4fd, 0x1f4fd),
    (0x1f508, 0x1f508),
    (0x1f50d, 0x1f50d),
    (0x1f512, 0x1f513),
    (0x1f549, 0x1f54a),
    (0x1f550, 0x1f567),
    (0x1f56f, 0x1f570),
    (0x1f573, 0x1f579),
    (0x1f587, 0x1f587),
    (0x1f58a, 0x1f58d),
    (0x1f590, 0x1f590),
    (0x1f5a5, 0x1f5a5),
    (0x1f5a8, 0x1f5a8),
    (0x1f5b1, 0x1f5b2),
    (0x1f5bc, 0x1f5bc),
    (0x1f5c2, 0x1f5c4),
    (0x1f5d1, 0x1f5d3),
    (0x1f5dc, 0x1f5de),
    (0x1f5e1, 0x1f5e1),
    (0x1f5e3, 0x1f5e3),
    (0x1f5e8, 0x1f5e8),
    (0x1f5ef, 0x1f5ef),
    (0x1f5f3, 0x1f5f3),
    (0x1f5fa, 0x1f5fa),
    (0x1f610, 0x1f610),
    (0x1f687, 0x1f687),
    (0x1f68d, 0x1f68d),
    (0x1f691, 0x1f691),
    (0x1f694, 0x1f694),
    (0x1f698, 0x1f698),
    (0x1f6ad, 0x1f6ad),
    (0x1f6b2, 0x1f6b2),
    (0x1f6b9, 0x1f6ba),
    (0x1f6bc, 0x1f6bc),
    (0x1f6cb, 0x1f6cb),
    (0x1f6cd, 0x1f6cf),
    (0x1f6e0, 0x1f6e5),
    (0x1f6e9, 0x1f6e9),
    (0x1f6f0, 0x1f6f0),
    (0x1f6f3, 0x1f6f3),
];

/// Whether `c` has both a text and an emoji presentation that VS15 and
/// VS16 select between.
pub fn is_emoji_variation_base(c: char) -> bool {
    let code = u32::from(c);
    EMOJI_VARIATION_BASES
        .binary_search_by(|&(first, last)| {
            if last < code {
                std::cmp::Ordering::Less
            } else if first > code {
                std::cmp::Ordering::Greater
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}
