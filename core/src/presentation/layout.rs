//! Placing numbers on screen: each hit keeps the offset it was given while its neighbors appear and fade.
use super::*;

// Include critical-marker geometry in the number bounds. Rise has a separate
// viewport-clipped slash, so its slash does not enlarge the digit placement box.
// Wilds reserves stars; Classic reserves its top/bottom critical line.
fn solid_bounds(
    ink: Rect,
    pos: Point,
    pixels: f32,
    advance: f32,
    unit: f32,
    critical: Critical,
    style: Style,
) -> Rect {
    if critical == Critical::None || style == Style::Rise {
        return ink;
    }
    if style == Style::Wilds {
        let center = (ink.left + ink.right) * 0.5;
        let half_height = pixels * WILDS_STAR_HEIGHT * 0.5;
        let y = if critical == Critical::Positive {
            ink.top - 2.0 * unit - half_height
        } else {
            ink.bottom + 2.0 * unit + half_height
        };
        let width = pixels * 0.38078224 * WILDS_CRIT_SCALE;
        return ink.united(Rect {
            left: center - width,
            top: y - half_height,
            right: center + width,
            bottom: y + half_height,
        });
    }
    let stroke = 1.25 * unit;
    let y = if critical == Critical::Positive {
        pos.y - 2.0 * stroke
    } else {
        pos.y + pixels + 2.0 * stroke
    };
    ink.united(Rect {
        left: pos.x - 2.0 * stroke,
        top: y - 2.0 * stroke,
        right: pos.x + advance + 2.0 * stroke,
        bottom: y + 2.0 * stroke,
    })
}
#[derive(Clone, Copy, Default)]
// Remember one offset for each live hit identity. Reusing it across frames
// prevents numbers from jumping around as neighbors appear, fade or expire.
struct PlacementEntry {
    key: HitKey,
    offset: Point,
    live: bool,
}
pub struct Placement {
    entries: [PlacementEntry; 128],
    viewport: [f32; 4],
    scale: f32,
    style: Style,
    epoch: u32,
}
impl Default for Placement {
    fn default() -> Self {
        Self {
            entries: [PlacementEntry::default(); 128],
            viewport: [0.0; 4],
            scale: 0.0,
            style: Style::Wilds,
            epoch: 0,
        }
    }
}
impl Placement {
    pub fn reset(&mut self) {
        for entry in &mut self.entries {
            entry.live = false;
        }
        self.viewport = [0.0; 4];
    }
}
/// Reserve peak-animation bounds once per hit, then keep its chosen offset across frames.
pub fn layout(
    model: &Model,
    view: &View,
    now: f32,
    out: &mut [DrawNumber; 128],
    cache: &mut Placement,
    mut measure: impl FnMut(&[u8; 12], f32, Style) -> Option<TextMetrics>,
) -> usize {
    let s = model.settings;
    // Convert r25's reference size into this viewport's pixels, then apply user
    // scale. unit is the spacing unit used for margins and Wilds critical markers.
    let base = (if s.style == Style::Rise {
        RISE_BASE_PIXELS
    } else {
        BASE_PIXELS
    }) * view.height
        / 720.0
        * s.scale;
    let unit = base / 24.0;
    if !now.is_finite()
        || !s.enabled
        || !s.valid()
        || !unit.is_finite()
        || unit <= 0.0
        || model.count == 0
    {
        cache.reset();
        return 0;
    }
    let epoch = model.numbers[0].key.epoch;
    let viewport = [view.x, view.y, view.width, view.height];
    // A changed viewport/style/scale/epoch invalidates previous offsets because
    // their boxes were measured under different geometry or a different session.
    if cache.viewport != viewport
        || cache.scale != s.scale
        || cache.style != s.style
        || cache.epoch != epoch
    {
        cache.reset();
    }
    cache.viewport = viewport;
    cache.scale = s.scale;
    cache.style = s.style;
    cache.epoch = epoch;
    // Free cached slots after their matching live event expires. Surviving keys
    // retain their offsets; an unrelated new hit may reuse an inactive slot.
    for item in &mut cache.entries {
        if item.live
            && !model.numbers[..model.count].iter().any(|e| {
                e.key == item.key && now >= e.captured_at && now - e.captured_at < s.lifetime
            })
        {
            item.live = false;
        }
    }
    // Try a fixed set of nearby offsets in base-size units. The centered choice
    // comes first; area/distance scoring later chooses the least crowded valid box.
    const CANDIDATES: [(f32, f32); 17] = [
        (0.0, 0.0),
        (-0.8, 0.0),
        (0.8, 0.0),
        (0.0, -0.5),
        (0.0, 0.5),
        (-0.8, -0.5),
        (0.8, -0.5),
        (-0.8, 0.5),
        (0.8, 0.5),
        (-1.6, 0.0),
        (1.6, 0.0),
        (-1.6, -1.0),
        (1.6, -1.0),
        (-1.6, 1.0),
        (1.6, 1.0),
        (0.0, -1.0),
        (0.0, 1.0),
    ];
    // View::screen carries a zero matrix; only a finite non-zero matrix is a camera.
    let camera = view.world_to_clip.iter().all(|x| x.is_finite())
        && view.world_to_clip.iter().any(|&x| x != 0.0);
    let mut count = 0;
    for &e in &model.numbers[..model.count] {
        let age = now - e.captured_at;
        if age < 0.0 || age >= s.lifetime || !visible(e, s) {
            continue;
        }
        // With a camera, an out-of-view hit stays hidden at its world position and
        // appears once the view turns to it. Failed captures/cameras use screen center.
        let anchor = match e.position {
            Some(p) if camera => match project(p, view) {
                Some(anchor) => anchor,
                None => continue,
            },
            _ => Point {
                x: view.x + view.width * 0.5,
                y: view.y + view.height * 0.5,
            },
        };
        let m = motion(age, s.lifetime, s.style);
        // Rise weak-hitzone digits are 1.4 times the ordinary settled size. Other
        // styles indicate weak hitzones with tint while keeping their base size.
        let settled = base
            * if s.style == Style::Rise && tint(e) == Tint::Weak {
                1.4
            } else {
                1.0
            };
        // Reserve the entrance's largest size before choosing an offset. Placement
        // based only on the current shrinking glyphs would admit overlapping new hits.
        let peak_pixels = settled * if s.style == Style::Classic { 1.25 } else { 1.2 };
        let mut d = DrawNumber {
            pixels: settled * m.scale,
            unit,
            classic_stroke: 1.25 * view.height / 720.0,
            opacity: m.opacity,
            style: s.style,
            color: rgb(tint(e), s.style),
            critical: if e.source == Source::Tick {
                Critical::None
            } else {
                e.critical
            },
            key: e.key,
            text: digits(e.total_damage),
            ..DrawNumber::default()
        };
        // Keep the slash anchored to the world impact before applying digit offsets.
        // Moving digits to avoid overlap must not move the critical slash with them.
        if s.style == Style::Rise {
            d.slash = rise_slash(anchor, e.key, age, view);
        }
        // Measure actual baked glyph ink at both animated and peak sizes. An absent
        // font/glyph prevents drawing this number; guessed widths would change layout.
        let (Some(current), Some(peak)) = (
            measure(&d.text, d.pixels, s.style),
            measure(&d.text, peak_pixels, s.style),
        ) else {
            continue;
        };
        if !current.ink.valid()
            || !peak.ink.valid()
            || !current.advance.is_finite()
            || !peak.advance.is_finite()
        {
            continue;
        }
        // Place text above the impact by eight reference pixels and subtract upward
        // animation travel. Horizontal centering uses total advance, including spacing.
        let cy = anchor.y - 8.0 * view.height / 720.0 - m.rise * view.height / 720.0;
        d.position = Point {
            x: anchor.x - current.advance * 0.5,
            y: cy,
        };
        d.advance = current.advance;
        let peak_pos = Point {
            x: anchor.x - peak.advance * 0.5,
            y: cy,
        };
        // Wilds marker gaps follow the user-scaled number size. Classic marker
        // spacing/stroke follows viewport scale independently, matching r25.
        let marker_unit = if s.style == Style::Wilds {
            unit
        } else {
            view.height / 720.0
        };
        // The reservation contains peak digit ink, critical markers and shadow
        // padding. Later hits compare against this box rather than just text width.
        let reserved = solid_bounds(
            peak.ink.shifted(peak_pos),
            peak_pos,
            peak_pixels,
            peak.advance,
            marker_unit,
            d.critical,
            s.style,
        );
        let shadow = match s.style {
            Style::Rise => peak_pixels * 0.13,
            Style::Wilds => unit,
            Style::Classic => 1.25 * view.height / 720.0,
        };
        let reserved = reserved.expand(shadow + if s.style != Style::Classic { 1.0 } else { 0.0 });
        let existing = cache
            .entries
            .iter()
            .position(|item| item.live && item.key == d.key);
        // An existing hit keeps its offset. For a new hit, score candidates against
        // numbers already laid out this frame; choose less overlap first, then less
        // distance from the original anchor. Reject boxes outside the viewport.
        let entry = if let Some(index) = existing {
            index
        } else {
            let mut best: Option<(Point, f32, f32)> = None;
            for (x, y) in CANDIDATES {
                // Spread scales every offset; at 1.0 the products equal the unscaled ones exactly.
                let offset = Point {
                    x: x * base * s.spread,
                    y: y * base * s.spread,
                };
                let r = reserved.shifted(offset);
                if !r.inside(view) {
                    continue;
                }
                let area = out[..count]
                    .iter()
                    .map(|n| r.overlap(n.reserve, unit))
                    .sum::<f32>();
                // Squared distance orders candidates without a square root. Ties preserve
                // the fixed candidate ordering because only strictly better scores replace best.
                let distance = offset.x * offset.x + offset.y * offset.y;
                if best.is_none_or(|(_, a, b)| area < a || (area == a && distance < b)) {
                    best = Some((offset, area, distance));
                }
            }
            let Some((offset, _, _)) = best else {
                continue;
            };
            let Some(index) = cache.entries.iter().position(|item| !item.live) else {
                continue;
            };
            cache.entries[index] = PlacementEntry {
                key: d.key,
                offset,
                live: true,
            };
            index
        };
        d.offset = cache.entries[entry].offset;
        d.position.x += d.offset.x;
        d.position.y += d.offset.y;
        // Wilds/Rise truncate text origins to whole pixels for their atlas effects.
        // Classic retains subpixel positioning from the projected/animated coordinates.
        if s.style != Style::Classic {
            d.position.x = d.position.x as i32 as f32;
            d.position.y = d.position.y as i32 as f32;
        }
        d.ink = current.ink.shifted(d.position);
        d.reserve = reserved.shifted(d.offset);
        d.solid = solid_bounds(
            d.ink,
            d.position,
            d.pixels,
            d.advance,
            marker_unit,
            d.critical,
            s.style,
        )
        .expand(shadow);
        // Even a cached placement is skipped if current motion pushes its visible
        // bounds offscreen; the offset itself remains stable for the hit.
        if !d.solid.inside(view) {
            continue;
        }
        let half_height = if s.style == Style::Wilds {
            d.pixels * WILDS_STAR_HEIGHT * 0.5
        } else {
            2.0 * unit
        };
        // Positive critical markers go above the visible ink; negative markers go
        // below. Center on ink rather than advance so asymmetric digits stay aligned.
        d.star = Point {
            x: (d.ink.left + d.ink.right) * 0.5,
            y: if d.critical == Critical::Positive {
                d.ink.top - 2.0 * unit - half_height
            } else {
                d.ink.bottom + 2.0 * unit + half_height
            },
        };
        out[count] = d;
        count += 1;
    }
    count
}
