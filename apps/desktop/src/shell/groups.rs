// SPDX-License-Identifier: GPL-3.0-or-later

//! Connected groups of touching skin windows, composited into one surface per group.
//!
//! Docked skin windows (e.g. Main, Equalizer and Playlist) touch along their edges. Putting
//! each touching group in a single transparent OS window keeps them as one entry in window
//! switchers and docks, prevents a window manager from clamping one member behind another,
//! and lets the whole docked player move together without tearing. Standalone windows
//! (Preferences, Effects, Media Library, dialogs, tooltips) stay one window each.

use std::collections::HashMap;

use alpaca_app::{Area, View};

use crate::present::Part;

/// The parts of an `alpaca_app::View` that grouping and compositing inspect.
pub(super) struct Source<'a> {
    pub(super) id: u32,
    pub(super) frame: Area,
    pub(super) w: i32,
    pub(super) h: i32,
    pub(super) pixels: &'a [u32],
    pub(super) generation: u64,
    pub(super) changed: Part,
    pub(super) shadow: bool,
    pub(super) opacity: i32,
    pub(super) passive: bool,
}

impl<'a> Source<'a> {
    pub(super) fn from_view(view: &'a View<'a>) -> Source<'a> {
        let c = view.changed;
        Source {
            id: view.id,
            frame: view.frame,
            w: view.w,
            h: view.h,
            pixels: view.pixels,
            generation: view.generation,
            changed: Part {
                x: c.left,
                y: c.top,
                w: c.width,
                h: c.height,
            },
            shadow: view.shadow,
            opacity: view.opacity,
            passive: view.passive,
        }
    }
}

/// One OS window's worth of app views: either a connected group of touching skin windows, or
/// one standalone app window.
pub(super) struct Cluster {
    /// Stable id for the OS window: the main window's id when the group holds it, else the
    /// smallest member id.
    pub(super) id: u32,
    /// Bounding rectangle of all members on the desktop, in points.
    pub(super) frame: Area,
    /// Pixels of a member per layout pixel (1 for app panels; the skin's zoom for skins).
    pub(super) zoom: i32,
    /// Opacity in percent, shared by every member of the group.
    pub(super) opacity: i32,
    pub(super) shadow: bool,
    pub(super) passive: bool,
    /// Indices into the `views` slice passed to [`group_views`], in bottom-to-top order.
    pub(super) members: Vec<usize>,
}

/// Whether `a` and `b` share interior area (not merely touching an edge).
fn overlaps(a: Area, b: Area) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

/// Whether `a` and `b` share a docking edge without overlapping in their interiors.
/// Overlapping windows stay separate OS windows so dragging one over another never shifts
/// or resizes the stationary window underneath.
fn docked(a: Area, b: Area) -> bool {
    if overlaps(a, b) {
        return false;
    }
    let touch_x = a.x == b.x + b.w || b.x == a.x + a.w;
    let span_y = a.y < b.y + b.h && b.y < a.y + a.h;
    let touch_y = a.y == b.y + b.h || b.y == a.y + a.h;
    let span_x = a.x < b.x + b.w && b.x < a.x + a.w;
    (touch_x && span_y) || (touch_y && span_x)
}

/// Smallest rectangle enclosing both `a` and `b`.
fn around(a: Area, b: Area) -> Area {
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    let right = (a.x + a.w).max(b.x + b.w);
    let bottom = (a.y + a.h).max(b.y + b.h);
    Area::new(x, y, right - x, bottom - y)
}

/// Whether `frame` extends past the edges of every screen work area (where a window manager
/// like GNOME Mutter would clamp a programmatic `ConfigureWindow` back inside).
pub(super) fn outside_work_area(frame: Area, screens: &[Area]) -> bool {
    !screens.is_empty()
        && !screens.iter().any(|s| {
            frame.x >= s.x
                && frame.y >= s.y
                && frame.x + frame.w <= s.x + s.w
                && frame.y + frame.h <= s.y + s.h
        })
}

/// Groups edge-docked non-overlapping skin windows into connected clusters; standalone
/// windows (shadows or passive tooltips) each become their own cluster.
///
/// Existing docked pairs from `prev` are preserved first so a third floating window
/// overlapping one member (e.g. Playlist overlapping EQ while brushing Main's edge) can
/// never tear apart an already-docked pair. Two clusters merge only when they share a
/// docking edge and have zero overlapping members. Clusters are returned bottom-to-top.
pub(super) fn group_views(
    views: &[Source<'_>],
    main: Option<u32>,
    prev: &HashMap<u32, u32>,
) -> Vec<Cluster> {
    let is_standalone = |v: &Source<'_>| v.shadow || v.passive;
    // Phase 1: keep still-docked non-overlapping windows from the same previous cluster together
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut by_prev: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut ungrouped: Vec<usize> = Vec::new();
    for (i, view) in views.iter().enumerate() {
        if is_standalone(view) {
            continue;
        }
        if let Some(&gid) = prev.get(&view.id) {
            by_prev.entry(gid).or_default().push(i);
        } else {
            ungrouped.push(i);
        }
    }
    for members in by_prev.into_values() {
        let mut taken = vec![false; members.len()];
        for start in 0..members.len() {
            if taken[start] {
                continue;
            }
            taken[start] = true;
            let mut group = vec![members[start]];
            let mut cursor = 0;
            while cursor < group.len() {
                let at = views[group[cursor]].frame;
                for (pos, &other) in members.iter().enumerate() {
                    let frame = views[other].frame;
                    if !taken[pos]
                        && docked(at, frame)
                        && !group.iter().any(|&m| overlaps(views[m].frame, frame))
                    {
                        taken[pos] = true;
                        group.push(other);
                    }
                }
                cursor += 1;
            }
            groups.push(group);
        }
    }
    for i in ungrouped {
        groups.push(vec![i]);
    }
    // Phase 2: merge any two clusters that touch along an edge without any overlapping members
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for a in 0..groups.len() {
            for b in (a + 1)..groups.len() {
                let touches = groups[a].iter().any(|&i| {
                    groups[b]
                        .iter()
                        .any(|&j| docked(views[i].frame, views[j].frame))
                });
                let clashes = groups[a].iter().any(|&i| {
                    groups[b]
                        .iter()
                        .any(|&j| overlaps(views[i].frame, views[j].frame))
                });
                if touches && !clashes {
                    let other = groups.remove(b);
                    groups[a].extend(other);
                    merged = true;
                    break 'outer;
                }
            }
        }
    }
    let mut clusters: Vec<(usize, Cluster)> = Vec::new();
    for mut group in groups {
        group.sort_unstable();
        let top = *group.last().unwrap_or(&0);
        clusters.push((top, build_cluster(&group, views, main)));
    }
    for (i, view) in views.iter().enumerate() {
        if is_standalone(view) {
            clusters.push((i, build_cluster(&[i], views, main)));
        }
    }
    clusters.sort_by_key(|(top, _)| *top);
    clusters.into_iter().map(|(_, cluster)| cluster).collect()
}

/// Groups views while a drag is active: preserves the previous cluster assignment in `prev`
/// so no two OS windows can ever merge, disappear, or flicker mid-drag when their edges brush
/// past each other. Only ids listed in `split` (windows that detached from their cluster at
/// the start of the drag) break out into their own standalone clusters.
pub(super) fn group_views_locked(
    views: &[Source<'_>],
    main: Option<u32>,
    prev: &HashMap<u32, u32>,
    split: &[u32],
) -> Vec<Cluster> {
    let mut by_group: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut solo: Vec<usize> = Vec::new();
    for (i, view) in views.iter().enumerate() {
        if view.shadow || view.passive || split.contains(&view.id) {
            solo.push(i);
        } else if let Some(&group) = prev.get(&view.id) {
            by_group.entry(group).or_default().push(i);
        } else {
            solo.push(i);
        }
    }
    let mut clusters: Vec<(usize, Cluster)> = Vec::new();
    for mut members in by_group.into_values() {
        members.sort_unstable();
        let top = *members.last().unwrap_or(&0);
        clusters.push((top, build_cluster(&members, views, main)));
    }
    for i in solo {
        clusters.push((i, build_cluster(&[i], views, main)));
    }
    clusters.sort_by_key(|(top, _)| *top);
    clusters.into_iter().map(|(_, cluster)| cluster).collect()
}

fn build_cluster(members: &[usize], views: &[Source<'_>], main: Option<u32>) -> Cluster {
    let first = &views[members[0]];
    let mut frame = first.frame;
    let mut id = first.id;
    let mut has_main = Some(first.id) == main;
    for &index in &members[1..] {
        let view = &views[index];
        frame = around(frame, view.frame);
        if Some(view.id) == main {
            has_main = true;
            id = view.id;
        } else if !has_main && view.id < id {
            id = view.id;
        }
    }
    let zoom = (first.frame.w / first.w.max(1)).max(1);
    Cluster {
        id,
        frame,
        zoom,
        opacity: first.opacity,
        shadow: first.shadow,
        passive: first.passive,
        members: members.to_vec(),
    }
}

/// Snapshot of one member inside a composited buffer: `(id, rel_x, rel_y, w, h, generation)`.
type Slot = (u32, i32, i32, i32, i32, u64);

/// Reusable pixel buffer for compositing a multi-member [`Cluster`]. A single-member cluster
/// bypasses this buffer and passes its view's pixels straight to the surface.
#[derive(Default)]
pub(super) struct Composite {
    pixels: Vec<u32>,
    size: (i32, i32),
    slots: Vec<Slot>,
}

/// Result of updating a [`Composite`] for one step.
pub(super) struct DrawResult {
    /// Width and height of the pixel buffer (in layout pixels, before `zoom`).
    pub(super) w: i32,
    pub(super) h: i32,
    /// Changed rectangle in layout pixels, or `None` when the whole surface must be redrawn.
    pub(super) changed: Option<Part>,
}

impl Composite {
    /// Forces the next [`Composite::update`] to redraw every pixel.
    pub(super) fn invalidate(&mut self) {
        self.slots.clear();
    }

    /// Updates the composite buffer from `cluster` and `views`. Returns `None` when every
    /// member and its relative placement match the previous step.
    pub(super) fn update(&mut self, cluster: &Cluster, views: &[Source<'_>]) -> Option<DrawResult> {
        if cluster.members.len() == 1 {
            return self.update_single(cluster, &views[cluster.members[0]]);
        }
        let zoom = cluster.zoom.max(1);
        // The views of a docked receiver share one pixel density. On Retina the backing
        // buffer has twice as many pixels as the desktop frame has points.
        let first = &views[cluster.members[0]];
        let density = (first.w / first.frame.w.max(1)).max(1);
        let pixels = |points: i32| points * density / zoom;
        let gw = pixels(cluster.frame.w).max(1);
        let gh = pixels(cluster.frame.h).max(1);
        let next_slots: Vec<Slot> = cluster
            .members
            .iter()
            .map(|&i| {
                let v = &views[i];
                let rx = pixels(v.frame.x - cluster.frame.x);
                let ry = pixels(v.frame.y - cluster.frame.y);
                (v.id, rx, ry, v.w, v.h, v.generation)
            })
            .collect();
        let same_layout = self.size == (gw, gh)
            && self.slots.len() == next_slots.len()
            && self
                .slots
                .iter()
                .zip(&next_slots)
                .all(|(a, b)| (a.0, a.1, a.2, a.3, a.4) == (b.0, b.1, b.2, b.3, b.4));
        if same_layout && self.slots == next_slots {
            return None;
        }
        let any_overlap = cluster_overlaps(cluster, views);
        if !same_layout || any_overlap {
            self.size = (gw, gh);
            self.pixels.clear();
            self.pixels.resize((gw * gh) as usize, 0);
            for (&index, &(_, rx, ry, _, _, _)) in cluster.members.iter().zip(&next_slots) {
                let v = &views[index];
                let full = Part {
                    x: 0,
                    y: 0,
                    w: v.w,
                    h: v.h,
                };
                blit(
                    v.pixels,
                    v.w,
                    &mut self.pixels,
                    gw,
                    gh,
                    (rx, ry),
                    full,
                    any_overlap,
                );
            }
            self.slots = next_slots;
            return Some(DrawResult {
                w: gw,
                h: gh,
                changed: None,
            });
        }
        // fast path: same layout and non-overlapping members, blit only dirty rectangles
        let mut dirty: Option<Part> = None;
        for (slot_idx, (&index, &(_, rx, ry, _, _, generation))) in
            cluster.members.iter().zip(&next_slots).enumerate()
        {
            let prev_gen = self.slots[slot_idx].5;
            if prev_gen == generation {
                continue;
            }
            let v = &views[index];
            let part = if prev_gen != 0 && prev_gen + 1 == generation {
                v.changed.within(v.w, v.h)
            } else {
                Part {
                    x: 0,
                    y: 0,
                    w: v.w,
                    h: v.h,
                }
            };
            blit(
                v.pixels,
                v.w,
                &mut self.pixels,
                gw,
                gh,
                (rx, ry),
                part,
                false,
            );
            let shifted = Part {
                x: rx + part.x,
                y: ry + part.y,
                w: part.w,
                h: part.h,
            }
            .within(gw, gh);
            if shifted.w > 0 && shifted.h > 0 {
                dirty = Some(dirty.map_or(shifted, |acc| acc.union(shifted)));
            }
        }
        self.slots = next_slots;
        dirty.map(|part| DrawResult {
            w: gw,
            h: gh,
            changed: Some(part),
        })
    }

    fn update_single(&mut self, cluster: &Cluster, v: &Source<'_>) -> Option<DrawResult> {
        let slot = (v.id, 0, 0, v.w, v.h, v.generation);
        let prev = self.slots.first().copied();
        let same_shape = self.slots.len() == 1
            && prev.is_some_and(|p| (p.0, p.3, p.4) == (v.id, v.w, v.h))
            && self.size == (v.w, v.h);
        if same_shape && prev == Some(slot) {
            return None;
        }
        let changed = if same_shape && prev.is_some_and(|p| p.5 != 0 && p.5 + 1 == v.generation) {
            Some(v.changed)
        } else {
            None
        };
        let _ = cluster;
        self.size = (v.w, v.h);
        self.pixels.clear();
        self.slots.clear();
        self.slots.push(slot);
        Some(DrawResult {
            w: v.w,
            h: v.h,
            changed,
        })
    }

    /// The pixel slice to hand to `Surface::show`: zero-copy for a single-member cluster, or
    /// the composited buffer for a multi-member cluster.
    pub(super) fn pixels<'a>(&'a self, cluster: &Cluster, views: &'a [Source<'a>]) -> &'a [u32] {
        if cluster.members.len() == 1 {
            views[cluster.members[0]].pixels
        } else {
            &self.pixels
        }
    }
}

fn cluster_overlaps(cluster: &Cluster, views: &[Source<'_>]) -> bool {
    for (i, &a) in cluster.members.iter().enumerate() {
        for &b in &cluster.members[i + 1..] {
            if overlaps(views[a].frame, views[b].frame) {
                return true;
            }
        }
    }
    false
}

/// Copies `part` of `src` (`src_w` pixels wide) into `dst` (`dst_w` by `dst_h`) at `offset`.
/// When `blend` is true, premultiplied alpha-over compositing is used so overlapping windows
/// respect transparent cutouts.
#[allow(clippy::too_many_arguments)]
fn blit(
    src: &[u32],
    src_w: i32,
    dst: &mut [u32],
    dst_w: i32,
    dst_h: i32,
    offset: (i32, i32),
    part: Part,
    blend: bool,
) {
    let (sw, dw, dh) = (src_w as usize, dst_w as usize, dst_h as usize);
    let x0 = part.x.max(0);
    let y0 = part.y.max(0);
    let x1 = (part.x + part.w).min(src_w);
    let y1 = (part.y + part.h).min((src.len() / sw.max(1)) as i32);
    for sy in y0..y1 {
        let dy = offset.1 + sy;
        if dy < 0 || dy as usize >= dh {
            continue;
        }
        let dx0 = (offset.0 + x0).max(0);
        let dx1 = (offset.0 + x1).min(dst_w);
        if dx1 <= dx0 {
            continue;
        }
        let sx0 = (dx0 - offset.0) as usize;
        let len = (dx1 - dx0) as usize;
        let srow = &src[sy as usize * sw + sx0..sy as usize * sw + sx0 + len];
        let drow = &mut dst[dy as usize * dw + dx0 as usize..dy as usize * dw + dx0 as usize + len];
        if blend {
            for (d, &s) in drow.iter_mut().zip(srow) {
                *d = over(s, *d);
            }
        } else {
            drow.copy_from_slice(srow);
        }
    }
}

/// Premultiplied `0xAARRGGBB` alpha-over: `fg` over `bg`.
fn over(fg: u32, bg: u32) -> u32 {
    let a = fg >> 24;
    if a == 255 {
        return fg;
    }
    if a == 0 {
        return bg;
    }
    let inv = 255 - a;
    let mix = |shift: u32| -> u32 {
        let f = (fg >> shift) & 0xff;
        let b = (bg >> shift) & 0xff;
        (f + (b * inv + 127) / 255).min(255)
    };
    (mix(24) << 24) | (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{group_views, group_views_locked, outside_work_area, over, Composite, Source};
    use crate::present::Part;
    use alpaca_app::Area;

    fn view(id: u32, frame: Area, pixels: &[u32], generation: u64) -> Source<'_> {
        Source {
            id,
            frame,
            w: frame.w,
            h: frame.h,
            pixels,
            generation,
            changed: Part {
                x: 0,
                y: 0,
                w: frame.w,
                h: frame.h,
            },
            shadow: false,
            opacity: 100,
            passive: false,
        }
    }

    #[test]
    fn double_density_cluster_places_library_below_player_in_backing_pixels() {
        let mut views = [
            view(1, Area::new(10, 10, 2, 1), &[1; 8], 1),
            view(2, Area::new(10, 11, 2, 1), &[2; 8], 1),
        ];
        for v in &mut views {
            (v.w, v.h) = (4, 2);
        }
        let clusters = group_views(&views, Some(1), &HashMap::new());
        let mut buffer = Composite::default();
        let draw = buffer.update(&clusters[0], &views).unwrap();
        assert_eq!((draw.w, draw.h), (4, 4));
        assert_eq!(&buffer.pixels[8..], &[2; 8]);
        views[1].generation += 1;
        views[1].changed = Part {
            x: 1,
            y: 1,
            w: 1,
            h: 1,
        };
        let damage = buffer
            .update(&clusters[0], &views)
            .unwrap()
            .changed
            .unwrap();
        assert_eq!((damage.x, damage.y), (1, 3));
    }

    #[test]
    fn touching_skin_windows_form_one_cluster_headed_by_main() {
        let p = [0xff11_2233; 4 * 2];
        let views = [
            view(2, Area::new(10, 12, 4, 2), &p, 1),
            view(1, Area::new(10, 10, 4, 2), &p, 1),
            view(3, Area::new(100, 100, 4, 2), &p, 1),
        ];
        let empty = HashMap::new();
        let clusters = group_views(&views, Some(1), &empty);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0].id, 1);
        assert_eq!(clusters[0].frame, Area::new(10, 10, 4, 4));
        assert_eq!(clusters[0].members, vec![0, 1]);
        assert_eq!(clusters[1].id, 3);
        assert_eq!(clusters[1].frame, Area::new(100, 100, 4, 2));
    }

    #[test]
    fn overlapping_windows_stay_separate_and_locked_drags_never_merge_mid_drag() {
        let empty = HashMap::new();
        let p = [0xff11_2233; 4 * 2];
        // overlapping by 1px vertically: must stay separate so dragging never shakes the host
        let overlapping = [
            view(1, Area::new(10, 10, 4, 2), &p, 1),
            view(2, Area::new(10, 11, 4, 2), &p, 1),
        ];
        assert_eq!(group_views(&overlapping, Some(1), &empty).len(), 2);

        // Main (1) + EQ (2) in cluster 1, floating Playlist (3) in cluster 3:
        // when Main+EQ brushes Playlist's edge mid-drag, locked grouping MUST NOT merge them
        let touching = [
            view(1, Area::new(10, 10, 4, 2), &p, 1),
            view(2, Area::new(10, 12, 4, 2), &p, 1),
            view(3, Area::new(10, 14, 4, 2), &p, 1),
        ];
        let prev = HashMap::from([(1, 1), (2, 1), (3, 3)]);
        let locked = group_views_locked(&touching, Some(1), &prev, &[]);
        assert_eq!(locked.len(), 2);
        assert_eq!(locked[0].id, 1);
        assert_eq!(locked[0].members, vec![0, 1]);
        assert_eq!(locked[1].id, 3);
        assert_eq!(locked[1].members, vec![2]);

        // detaching window 3 out of docked cluster 1 splits only window 3 cleanly
        let all_one = HashMap::from([(1, 1), (2, 1), (3, 1)]);
        let detached = group_views_locked(&touching, Some(1), &all_one, &[3]);
        assert_eq!(detached.len(), 2);
        assert_eq!(detached[0].id, 1);
        assert_eq!(detached[0].frame, Area::new(10, 10, 4, 4));
        assert_eq!(detached[1].id, 3);
        assert_eq!(detached[1].frame, Area::new(10, 14, 4, 2));

        // once the drag ends (unlocked), edge-touching windows merge back into 1 cluster
        let merged = group_views(&touching, Some(1), &prev);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, 1);
        assert_eq!(merged[0].members, vec![0, 1, 2]);

        // floating Playlist (3) overlapping EQ (2) while touching Main (1)'s bottom edge
        // MUST NOT tear Main+EQ apart even after drag ends
        let conflict = [
            view(3, Area::new(8, 12, 4, 2), &p, 1),
            view(1, Area::new(10, 10, 4, 2), &p, 1),
            view(2, Area::new(10, 12, 4, 2), &p, 1),
        ];
        let kept = group_views(&conflict, Some(1), &prev);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].id, 3);
        assert_eq!(kept[1].id, 1);
        assert_eq!(kept[1].frame, Area::new(10, 10, 4, 4));
    }

    #[test]
    fn outside_work_area_detects_any_edge_overflow() {
        let screen = Area::new(66, 32, 759, 570);
        assert!(!outside_work_area(Area::new(100, 100, 275, 348), &[screen]));
        assert!(!outside_work_area(Area::new(66, 32, 275, 348), &[screen]));
        assert!(outside_work_area(Area::new(65, 100, 275, 348), &[screen]));
        assert!(outside_work_area(Area::new(100, 31, 275, 348), &[screen]));
        assert!(outside_work_area(Area::new(600, 100, 275, 348), &[screen]));
        assert!(outside_work_area(Area::new(100, 300, 275, 348), &[screen]));
    }

    #[test]
    fn standalone_shadow_windows_never_merge_with_skin_windows() {
        let empty = HashMap::new();
        let p = [0xff11_2233; 4 * 2];
        let mut prefs = view(0x8000_0001, Area::new(10, 10, 4, 2), &p, 1);
        prefs.shadow = true;
        let views = [view(1, Area::new(10, 10, 4, 2), &p, 1), prefs];
        let clusters = group_views(&views, Some(1), &empty);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters[0].id, 1);
        assert_eq!(clusters[1].id, 0x8000_0001);
    }

    #[test]
    fn compositing_blits_l_shaped_group_and_tracks_dirty_rects() {
        let empty = HashMap::new();
        let top = [0xffaa_0000; 2];
        let mut bottom = [0xff00_bb00; 3];
        let views = [
            view(1, Area::new(10, 10, 2, 1), &top, 1),
            view(2, Area::new(10, 11, 3, 1), &bottom, 1),
        ];
        let clusters = group_views(&views, Some(1), &empty);
        let mut comp = Composite::default();
        let draw = comp.update(&clusters[0], &views).expect("first draw");
        assert_eq!((draw.w, draw.h), (3, 2));
        assert!(draw.changed.is_none());
        assert_eq!(
            comp.pixels(&clusters[0], &views),
            &[
                0xffaa_0000,
                0xffaa_0000,
                0,
                0xff00_bb00,
                0xff00_bb00,
                0xff00_bb00
            ]
        );
        // unchanged generation produces no redraw
        assert!(comp.update(&clusters[0], &views).is_none());
        // incremental update of one pixel in the second window
        bottom[2] = 0xff00_00cc;
        let mut v2 = view(2, Area::new(10, 11, 3, 1), &bottom, 2);
        v2.changed = Part {
            x: 2,
            y: 0,
            w: 1,
            h: 1,
        };
        let views2 = [view(1, Area::new(10, 10, 2, 1), &top, 1), v2];
        let draw2 = comp.update(&clusters[0], &views2).expect("dirty draw");
        assert_eq!(
            draw2.changed,
            Some(crate::present::Part {
                x: 2,
                y: 1,
                w: 1,
                h: 1,
            })
        );
        assert_eq!(comp.pixels(&clusters[0], &views2)[5], 0xff00_00cc);
    }

    #[test]
    fn premultiplied_alpha_over_blends_translucent_pixels() {
        assert_eq!(over(0xff11_2233, 0xff44_5566), 0xff11_2233);
        assert_eq!(over(0x0000_0000, 0xff44_5566), 0xff44_5566);
        // 50% red (premultiplied 0x80_80_00_00) over opaque blue (0xff_00_00_ff)
        let mixed = over(0x8080_0000, 0xff00_00ff);
        assert_eq!(mixed >> 24, 0xff);
        assert_eq!((mixed >> 16) & 0xff, 0x80);
        assert_eq!(mixed & 0xff, 0x7f);
    }
}
