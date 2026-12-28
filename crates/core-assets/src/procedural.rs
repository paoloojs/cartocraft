//! Clean-room CC0 procedural starter stamp & symbol sprite generator.
//!
//! Provides instant, zero-external-asset RGBA8 cartographic props and scatter foliage
//! (crates, barrels, tables, chests, campfires, trees, boulders, mushrooms, towers)
//! with deterministic per-pixel shading and 3-channel RGB tint compatibility.

use crate::catalog::{AssetCategory, AssetEntry};
use crate::tex_cache::DecodedImage;
use core_schema::{AssetId, PackId};

/// Reserved pack ID for the built-in CC0 procedural starter asset kit.
pub const BUILTIN_PACK_ID: PackId = PackId(1_000_000);

/// First asset ID in the built-in procedural starter kit.
pub const BUILTIN_ASSET_ID_BASE: u64 = 10_001;

/// Built-in procedural stamp descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltinStampKind {
    /// Reinforced timber supply crate.
    WoodenCrate,
    /// Iron-banded oak barrel.
    OakBarrel,
    /// Rectangular tavern oak table.
    TavernTable,
    /// Iron-bound treasure chest with gold clasp.
    TreasureChest,
    /// Carved stone ritual altar.
    StoneAltar,
    /// Glowing stone-ringed campfire.
    Campfire,
    /// Arcane cyan rune circle.
    RuneCircle,
    /// Library wooden bookshelf.
    Bookshelf,
    /// Layered top-down evergreen pine tree.
    PineTree,
    /// Broadleaf oak canopy cluster.
    OakCanopy,
    /// Faceted mossy grey boulder.
    MossyBoulder,
    /// Pointed cavern stalagmite cluster.
    CaveStalagmite,
    /// Starburst forest fern bush.
    FernBush,
    /// Ring of red-capped woodland mushrooms.
    MushroomRing,
    /// Stylized cartographic mountain peak symbol.
    MountainPeak,
    /// Round stone keep watchtower roof symbol.
    Watchtower,
}

impl BuiltinStampKind {
    /// Complete ordered list of all 16 built-in procedural stamps.
    pub const ALL: [Self; 16] = [
        Self::WoodenCrate,
        Self::OakBarrel,
        Self::TavernTable,
        Self::TreasureChest,
        Self::StoneAltar,
        Self::Campfire,
        Self::RuneCircle,
        Self::Bookshelf,
        Self::PineTree,
        Self::OakCanopy,
        Self::MossyBoulder,
        Self::CaveStalagmite,
        Self::FernBush,
        Self::MushroomRing,
        Self::MountainPeak,
        Self::Watchtower,
    ];

    /// Stable [`AssetId`] for this built-in stamp.
    #[must_use]
    pub const fn asset_id(self) -> AssetId {
        AssetId(BUILTIN_ASSET_ID_BASE + self as u64)
    }

    /// Resolves a built-in [`AssetId`] back to its [`BuiltinStampKind`], if any.
    #[must_use]
    pub fn from_asset_id(id: AssetId) -> Option<Self> {
        let idx = id.0.checked_sub(BUILTIN_ASSET_ID_BASE)? as usize;
        Self::ALL.get(idx).copied()
    }

    /// Display name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::WoodenCrate => "Wooden Crate",
            Self::OakBarrel => "Oak Barrel",
            Self::TavernTable => "Tavern Table",
            Self::TreasureChest => "Treasure Chest",
            Self::StoneAltar => "Stone Altar",
            Self::Campfire => "Campfire",
            Self::RuneCircle => "Rune Circle",
            Self::Bookshelf => "Bookshelf",
            Self::PineTree => "Pine Tree",
            Self::OakCanopy => "Oak Canopy",
            Self::MossyBoulder => "Mossy Boulder",
            Self::CaveStalagmite => "Cave Stalagmite",
            Self::FernBush => "Fern Bush",
            Self::MushroomRing => "Mushroom Ring",
            Self::MountainPeak => "Mountain Peak",
            Self::Watchtower => "Watchtower",
        }
    }

    /// Search tags.
    #[must_use]
    pub const fn tags(self) -> &'static str {
        match self {
            Self::WoodenCrate => "crate box wood prop dungeon storage",
            Self::OakBarrel => "barrel keg tavern wood prop",
            Self::TavernTable => "table furniture wood tavern inn",
            Self::TreasureChest => "chest loot gold treasure dungeon",
            Self::StoneAltar => "altar stone temple ritual shrine",
            Self::Campfire => "fire camp flame light warmth wood",
            Self::RuneCircle => "magic arcane rune circle spell glow",
            Self::Bookshelf => "bookshelf library wood study prop",
            Self::PineTree => "tree pine conifer forest foliage scatter nature",
            Self::OakCanopy => "tree oak canopy forest foliage scatter nature",
            Self::MossyBoulder => "rock boulder stone moss scatter nature",
            Self::CaveStalagmite => "cave stalagmite rock spire dungeon scatter",
            Self::FernBush => "bush fern shrub plant foliage scatter nature",
            Self::MushroomRing => "mushroom fungi forest cavern scatter nature",
            Self::MountainPeak => "mountain peak overland symbol cartography",
            Self::Watchtower => "tower keep castle overland symbol settlement",
        }
    }

    /// Asset category bucket.
    #[must_use]
    pub const fn category(self) -> AssetCategory {
        match self {
            Self::PineTree
            | Self::OakCanopy
            | Self::MossyBoulder
            | Self::CaveStalagmite
            | Self::FernBush
            | Self::MushroomRing
            | Self::MountainPeak
            | Self::Watchtower => AssetCategory::Symbol,
            _ => AssetCategory::Object,
        }
    }
}

/// Returns the catalog entries for the built-in CC0 procedural starter kit.
#[must_use]
pub fn builtin_starter_entries() -> Vec<AssetEntry> {
    BuiltinStampKind::ALL
        .iter()
        .map(|&kind| AssetEntry {
            id: kind.asset_id(),
            pack_id: BUILTIN_PACK_ID,
            name: kind.name().to_string(),
            rel_path: format!(
                "builtin/{}.png",
                kind.name().to_ascii_lowercase().replace(' ', "_")
            ),
            category: kind.category(),
            tags: kind.tags().to_string(),
            byte_offset: 0,
            byte_size: 0,
        })
        .collect()
}

/// Synthesizes a crisp, top-down RGBA8 sprite for a built-in procedural [`AssetId`].
#[must_use]
pub fn synthesize_builtin_rgba(id: AssetId, size: u32, is_thumbnail: bool) -> Option<DecodedImage> {
    let kind = BuiltinStampKind::from_asset_id(id)?;
    let dim = size.clamp(16, 256);
    let mut rgba = vec![0u8; (dim * dim * 4) as usize];

    for y in 0..dim {
        for x in 0..dim {
            let u = (x as f32 + 0.5) / dim as f32 * 2.0 - 1.0; // -1..1
            let v = (y as f32 + 0.5) / dim as f32 * 2.0 - 1.0; // -1..1
            let px = shade_stamp_pixel(kind, u, v);
            let idx = ((y * dim + x) * 4) as usize;
            rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }

    Some(DecodedImage {
        id,
        width: dim,
        height: dim,
        rgba,
        is_thumbnail,
    })
}

fn shade_stamp_pixel(kind: BuiltinStampKind, u: f32, v: f32) -> [u8; 4] {
    let r = (u * u + v * v).sqrt();
    let ang = v.atan2(u);
    // Directional NW sunlight factor for crisp top-down 2.5D depth
    let sun = (1.0 - (u * 0.45 + v * 0.45)).clamp(0.55, 1.35);

    match kind {
        BuiltinStampKind::WoodenCrate => {
            if u.abs() > 0.78 || v.abs() > 0.78 {
                return soft_shadow(u - 0.08, v - 0.08, 0.80, 0.80);
            }
            let border = u.abs() > 0.64 || v.abs() > 0.64;
            let diag = (u - v).abs() < 0.11;
            let plank = ((v * 5.0).fract().abs() < 0.08) && !border;
            let base = if border || diag {
                [150.0, 102.0, 58.0]
            } else if plank {
                [92.0, 62.0, 34.0]
            } else {
                [172.0, 122.0, 72.0]
            };
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::OakBarrel => {
            if r > 0.78 {
                return circle_shadow(u - 0.07, v - 0.07, 0.80);
            }
            let hoop = r > 0.66 || (r > 0.36 && r < 0.44);
            let stave = ((u * 4.5).fract().abs() < 0.08) && !hoop;
            let base = if hoop {
                [88.0, 92.0, 102.0]
            } else if stave {
                [95.0, 64.0, 38.0]
            } else {
                [162.0, 110.0, 64.0]
            };
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::TavernTable => {
            if u.abs() > 0.88 || v.abs() > 0.56 {
                return soft_shadow(u - 0.06, v - 0.08, 0.88, 0.56);
            }
            let edge = u.abs() > 0.80 || v.abs() > 0.48;
            let grain = (v * 8.0 + (u * 3.0).sin() * 0.25).fract().abs() < 0.10;
            let base = if edge {
                [122.0, 78.0, 44.0]
            } else if grain {
                [136.0, 88.0, 50.0]
            } else {
                [166.0, 112.0, 66.0]
            };
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::TreasureChest => {
            if u.abs() > 0.80 || v.abs() > 0.56 {
                return soft_shadow(u - 0.06, v - 0.08, 0.80, 0.56);
            }
            let clasp = u.abs() < 0.12 && v > 0.22;
            let band = (u.abs() > 0.48 && u.abs() < 0.62) || v.abs() > 0.47 || u.abs() > 0.72;
            let base = if clasp {
                [235.0, 195.0, 75.0]
            } else if band {
                [92.0, 96.0, 108.0]
            } else {
                [142.0, 78.0, 42.0]
            };
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::StoneAltar => {
            if u.abs() > 0.84 || v.abs() > 0.58 {
                return soft_shadow(u - 0.06, v - 0.08, 0.84, 0.58);
            }
            let cloth = u.abs() < 0.26;
            let bevel = u.abs() > 0.72 || v.abs() > 0.46;
            let base = if cloth {
                [148.0, 42.0, 48.0]
            } else if bevel {
                [130.0, 134.0, 144.0]
            } else {
                [162.0, 165.0, 174.0]
            };
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::Campfire => {
            if r > 0.84 {
                return [0, 0, 0, 0];
            }
            if r < 0.36 {
                let core = 1.0 - r / 0.36;
                return [
                    255,
                    (145.0 + core * 105.0) as u8,
                    (40.0 + core * 140.0) as u8,
                    255,
                ];
            }
            if r < 0.60 && ((u.abs() < 0.14) || (v.abs() < 0.14)) {
                return lit_rgba([115.0, 72.0, 40.0], sun, 255);
            }
            let ring_stone = r > 0.56 && ((ang * 4.5).sin().abs() > 0.22);
            if ring_stone {
                lit_rgba([122.0, 120.0, 118.0], sun, 255)
            } else if r < 0.56 {
                [65, 42, 34, 210]
            } else {
                [0, 0, 0, 0]
            }
        }
        BuiltinStampKind::RuneCircle => {
            let outer = (r - 0.82).abs() < 0.055;
            let inner = (r - 0.56).abs() < 0.04;
            let star = r < 0.56 && ((ang * 3.0).cos().abs() < 0.12 || (r - 0.22).abs() < 0.04);
            let glyphs = r > 0.60 && r < 0.78 && ((ang * 8.0).sin() > 0.55);
            if outer || inner || star || glyphs {
                [105, 225, 255, 235]
            } else if r < 0.82 {
                [50, 160, 210, 42]
            } else {
                [0, 0, 0, 0]
            }
        }
        BuiltinStampKind::Bookshelf => {
            if u.abs() > 0.86 || v.abs() > 0.42 {
                return soft_shadow(u - 0.05, v - 0.07, 0.86, 0.42);
            }
            let frame = u.abs() > 0.78 || v.abs() > 0.30;
            if frame {
                return lit_rgba([122.0, 82.0, 48.0], sun, 255);
            }
            let book_slot = ((u + 0.78) * 10.0) as i32;
            let col = match book_slot.rem_euclid(5) {
                0 => [165.0, 54.0, 48.0],
                1 => [58.0, 110.0, 158.0],
                2 => [64.0, 132.0, 74.0],
                3 => [186.0, 148.0, 62.0],
                _ => [138.0, 78.0, 146.0],
            };
            lit_rgba(col, sun, 255)
        }
        BuiltinStampKind::PineTree => {
            let star = 0.76 + 0.16 * (ang * 7.0).cos() + 0.06 * (ang * 13.0).sin();
            if r > star {
                return circle_shadow(u - 0.10, v - 0.10, 0.82);
            }
            let layer = if r < 0.32 {
                [76.0, 138.0, 72.0]
            } else if r < 0.58 {
                [54.0, 108.0, 56.0]
            } else {
                [38.0, 82.0, 44.0]
            };
            lit_rgba(layer, sun, 255)
        }
        BuiltinStampKind::OakCanopy => {
            let lobes = 0.76 + 0.12 * (ang * 5.0 + 0.4).sin() + 0.07 * (ang * 9.0).cos();
            if r > lobes {
                return circle_shadow(u - 0.10, v - 0.10, 0.84);
            }
            let ripple = ((u * 6.0).sin() * (v * 6.0).cos()) * 14.0;
            let base = [72.0 + ripple * 0.5, 132.0 + ripple, 58.0 + ripple * 0.4];
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::MossyBoulder => {
            let rock_r = 0.72 + 0.14 * (ang * 3.0 + 0.7).cos() + 0.07 * (ang * 5.0).sin();
            if r > rock_r {
                return circle_shadow(u - 0.09, v - 0.09, 0.76);
            }
            let moss = u < -0.05 && v < 0.25 && ((u * 5.0 + v * 4.0).sin() > -0.15);
            let base = if moss {
                [72.0, 118.0, 62.0]
            } else {
                let facet = if u + v < 0.0 { 148.0 } else { 112.0 };
                [facet, facet + 2.0, facet + 6.0]
            };
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::CaveStalagmite => {
            let spike = 0.68 + 0.18 * (ang * 6.0).cos();
            if r > spike {
                return circle_shadow(u - 0.08, v - 0.08, 0.70);
            }
            let crest = (1.0 - r / spike).clamp(0.0, 1.0);
            let base = [
                96.0 + crest * 78.0,
                90.0 + crest * 72.0,
                86.0 + crest * 68.0,
            ];
            lit_rgba(base, sun, 255)
        }
        BuiltinStampKind::FernBush => {
            let frond = 0.56 + 0.34 * (ang * 8.0).cos().abs();
            if r > frond {
                return [0, 0, 0, 0];
            }
            let base = if r < 0.22 {
                [52.0, 102.0, 44.0]
            } else {
                [84.0, 148.0, 64.0]
            };
            lit_rgba(base, sun, 245)
        }
        BuiltinStampKind::MushroomRing => {
            let caps = [
                (-0.42f32, -0.22f32, 0.28f32),
                (0.36, -0.30, 0.25),
                (0.28, 0.36, 0.30),
                (-0.34, 0.34, 0.22),
            ];
            for (cx, cy, cr) in caps {
                let d = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
                if d < cr {
                    let spot = ((u - cx) * 14.0).sin() * ((v - cy) * 14.0).cos() > 0.62;
                    let base = if spot {
                        [245.0, 238.0, 224.0]
                    } else {
                        [196.0, 56.0, 52.0]
                    };
                    return lit_rgba(base, sun, 255);
                }
            }
            [0, 0, 0, 0]
        }
        BuiltinStampKind::MountainPeak => {
            // Classic cartographic shaded triangular peak
            let top_y = -0.78;
            let bot_y = 0.72;
            if v < top_y || v > bot_y {
                return [0, 0, 0, 0];
            }
            let half_w = ((v - top_y) / (bot_y - top_y)) * 0.84;
            if u.abs() > half_w {
                return [0, 0, 0, 0];
            }
            let snow = v < -0.26 + (u * 5.0).sin() * 0.06;
            let sunlit_side = u < (v * 0.12).sin() * 0.08;
            let base = if snow {
                if sunlit_side {
                    [236.0, 240.0, 248.0]
                } else {
                    [172.0, 184.0, 204.0]
                }
            } else if sunlit_side {
                [136.0, 128.0, 122.0]
            } else {
                [76.0, 74.0, 82.0]
            };
            [base[0] as u8, base[1] as u8, base[2] as u8, 255]
        }
        BuiltinStampKind::Watchtower => {
            if r > 0.82 {
                return circle_shadow(u - 0.08, v - 0.08, 0.84);
            }
            let crenel = r > 0.64 && ((ang * 4.0).sin() > 0.0);
            let roof = r < 0.56;
            let base = if crenel {
                [172.0, 174.0, 180.0]
            } else if roof {
                [166.0, 84.0, 62.0]
            } else {
                [122.0, 124.0, 132.0]
            };
            lit_rgba(base, sun, 255)
        }
    }
}

fn lit_rgba(rgb: [f32; 3], factor: f32, alpha: u8) -> [u8; 4] {
    [
        (rgb[0] * factor).clamp(0.0, 255.0) as u8,
        (rgb[1] * factor).clamp(0.0, 255.0) as u8,
        (rgb[2] * factor).clamp(0.0, 255.0) as u8,
        alpha,
    ]
}

fn soft_shadow(u: f32, v: f32, hw: f32, hh: f32) -> [u8; 4] {
    if u.abs() <= hw && v.abs() <= hh {
        [10, 12, 18, 95]
    } else {
        [0, 0, 0, 0]
    }
}

fn circle_shadow(u: f32, v: f32, radius: f32) -> [u8; 4] {
    if u * u + v * v <= radius * radius {
        [10, 12, 18, 95]
    } else {
        [0, 0, 0, 0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_kit_enumerates_and_synthesizes_every_stamp() {
        let entries = builtin_starter_entries();
        assert_eq!(entries.len(), 16);
        for entry in &entries {
            let img = synthesize_builtin_rgba(entry.id, 64, true).expect("synthesizes");
            assert_eq!(img.width, 64);
            assert_eq!(img.height, 64);
            assert_eq!(img.rgba.len(), 64 * 64 * 4);
            assert!(img.rgba.iter().skip(3).step_by(4).any(|&a| a > 0));
        }
    }
}
