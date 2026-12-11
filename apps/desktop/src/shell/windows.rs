// SPDX-License-Identifier: GPL-3.0-or-later

//! OS-window lifecycle for docked skin clusters and standalone app windows: creating, re-keying,
//! placing, compositing, retiring, and reconciling external window-manager moves, resizes, and
//! focus changes.

use std::collections::HashMap;
use std::time::Instant;

use alpaca_app::{App, Area, PREFERENCES_WINDOW};
use winit::dpi::PhysicalPosition;
use winit::event_loop::ActiveEventLoop;

use super::groups::{group_views, group_views_locked, outside_work_area, Cluster, Source};
use super::shown::{make_window, Shown, WindowKind};
use super::{DragState, Shell};
use crate::present;

/// Absorbed skin OS window kept briefly on X11 as a click-through overlay until the growing
/// merged cluster finishes its async resize and the compositor presents the merged pixels.
pub(super) struct Retiring {
    pub(super) host: u32,
    pub(super) retired_at: Instant,
    pub(super) ready_at: Option<Instant>,
    pub(super) shown: Shown,
}

impl Shell {
    /// Drops obsolete floating skin windows on a skin switch while keeping app-owned windows
    /// (Skin browser, Preferences, Media Library, tooltips) and reusing the main OS window
    /// in-place so open dialogs do not flicker, lose focus, or lose their owner window.
    pub(super) fn reset_skin_windows(&mut self) {
        self.vis.skin_changed();
        self.cursors.forget();
        let owner = self.owner.get();
        let new_main = self.app.as_ref().and_then(App::main_window);
        let old_main_id = if owner != 0 {
            self.shown
                .iter()
                .find(|(&id, shown)| {
                    id < PREFERENCES_WINDOW && present::handle(&shown.window) == owner
                })
                .map(|(&id, _)| id)
        } else {
            new_main.filter(|id| *id < PREFERENCES_WINDOW && self.shown.contains_key(id))
        };
        let mut reused_main = old_main_id.and_then(|id| self.shown.remove(&id));
        if let Some(shown) = reused_main.as_mut() {
            shown.composite.invalidate();
        }
        // drop only the old skin's remaining windows; app-owned windows stay untouched
        self.shown.retain(|&id, _| id >= PREFERENCES_WINDOW);
        self.retiring.clear();
        if let (Some(id), Some(shown)) = (new_main, reused_main) {
            self.shown.insert(id, shown);
        } else if owner != 0 {
            for shown in self.shown.values() {
                present::let_go(owner, present::handle(&shown.window));
            }
        }
        self.ids = self
            .shown
            .iter()
            .map(|(&id, shown)| (shown.window.id(), id))
            .collect();
        self.members.clear();
        self.order.clear();
        self.drag = DragState::Idle;
        self.split_out.clear();
        self.pending_cursor = None;
        self.stale = true;
    }

    /// Groups `sources` into OS window clusters, freezing cluster membership during any active
    /// drag so brushing past another window never merges or destroys its OS window mid-drag.
    pub(super) fn cluster_views(&self, sources: &[Source<'_>], main: Option<u32>) -> Vec<Cluster> {
        let prev: HashMap<u32, u32> = self
            .members
            .iter()
            .map(|(&mid, &(gid, _))| (mid, gid))
            .collect();
        if self.drag.is_active() || self.pressed {
            group_views_locked(sources, main, &prev, &self.split_out)
        } else {
            group_views(sources, main, &prev)
        }
    }

    /// Puts an OS window where the app has each docked skin group (and each standalone app
    /// window) and shows the pixels that changed.
    pub(super) fn apply(&mut self, event_loop: &ActiveEventLoop) {
        let Some(app) = self.app.as_ref() else {
            return;
        };
        let main = app.main_window();
        let on_top = app.on_top();
        let (frames, shadows, passive, member_map) = {
            let views = app.windows();
            let sources: Vec<Source<'_>> = views.iter().map(Source::from_view).collect();
            let clusters = self.cluster_views(&sources, main);
            let frames: Vec<(u32, Area)> = clusters.iter().map(|c| (c.id, c.frame)).collect();
            let shadows: Vec<u32> = clusters.iter().filter(|c| c.shadow).map(|c| c.id).collect();
            let passive: Vec<u32> = clusters
                .iter()
                .filter(|c| c.passive)
                .map(|c| c.id)
                .collect();
            let mut members = HashMap::with_capacity(sources.len());
            for cluster in &clusters {
                for &idx in &cluster.members {
                    let view = &sources[idx];
                    members.insert(view.id, (cluster.id, view.frame));
                }
            }
            (frames, shadows, passive, members)
        };
        let old_members = std::mem::replace(&mut self.members, member_map);
        self.rekey_main(main, &frames);
        self.rekey_split_host(main, &frames, &old_members);
        let old_sizes: Vec<(u32, (i32, i32))> = self
            .shown
            .iter()
            .map(|(&id, shown)| (id, (shown.frame.w, shown.frame.h)))
            .collect();
        // create new OS windows first (main group first, since others are owned by it) so
        // detaching a window paints and maps the new Utility window before the host shrinks
        let mut new: Vec<(u32, Area)> = frames
            .iter()
            .filter(|(id, _)| !self.shown.contains_key(id))
            .copied()
            .collect();
        new.sort_by_key(|(id, _)| Some(*id) != main);
        for (id, frame) in new {
            let owner = main
                .filter(|main| *main != id)
                .and_then(|main| self.shown.get(&main))
                .map(|main| present::handle(&main.window));
            let kind = if passive.contains(&id) {
                WindowKind::Passive
            } else if Some(id) != main && id < PREFERENCES_WINDOW {
                // keep focus on the currently grabbed window when splitting out a detached window
                // mid-drag; `restore_drag_focus` hands focus cleanly to the dragged window on drop
                WindowKind::Utility {
                    active: !self.pressed,
                }
            } else {
                WindowKind::Normal
            };
            let icon = self.icon.clone();
            let Some(mut shown) = make_window(event_loop, frame, on_top, owner, kind, icon) else {
                continue;
            };
            shown.surface.set_shadow(shadows.contains(&id));
            self.ids.insert(shown.window.id(), id);
            self.shown.insert(id, shown);
        }
        if let Some(main) = main.and_then(|id| self.shown.get(&id)) {
            self.owner.set(present::handle(&main.window));
            present::media_window(self.owner.get());
        }
        self.place(&frames, main);
        self.paint_clusters(main);
        self.retire_gone(&frames, &old_sizes);
        // every OS window in sight is in the group around the main one
        if let Some(lead) = main.and_then(|id| self.shown.get(&id)) {
            let lead = present::handle(&lead.window);
            for (id, shown) in &self.shown {
                if Some(*id) != main && shown.visible {
                    present::hold(lead, present::handle(&shown.window));
                }
            }
        }
        // bottom to top, as the skin has them; a tooltip is above them as it comes
        let ids: Vec<u32> = frames
            .iter()
            .map(|(id, _)| *id)
            .filter(|id| !passive.contains(id))
            .collect();
        if ids != self.order {
            let mut handles: Vec<present::Handle> = ids
                .iter()
                .filter_map(|id| self.shown.get(id))
                .map(|shown| present::handle(&shown.window))
                .collect();
            // keep click-through retiring overlays above the growing host until dropped
            handles.extend(
                self.retiring
                    .iter()
                    .map(|r| present::handle(&r.shown.window)),
            );
            present::order(&handles);
            self.order = ids;
        }
        self.follow_vis(event_loop);
    }

    /// Re-keys an existing OS window in `self.shown` from `from` to `to`, invalidating its
    /// composite and keeping focus and window-id lookup aligned.
    fn rekey_shown(&mut self, from: u32, to: u32) {
        if let Some(mut shown) = self.shown.remove(&from) {
            shown.composite.invalidate();
            self.ids.insert(shown.window.id(), to);
            self.shown.insert(to, shown);
            if self.focused == Some(from) {
                self.focused = Some(to);
            }
            self.order.clear();
        }
    }

    /// Re-keys the existing main OS window in-place when `main` switches layout id (e.g.
    /// shading/unshading the main window), avoiding destroy/create flicker and compositor
    /// open/close animations.
    fn rekey_main(&mut self, main: Option<u32>, frames: &[(u32, Area)]) {
        let Some(new_main) = main.filter(|id| !self.shown.contains_key(id)) else {
            return;
        };
        let owner = self.owner.get();
        let old_main = (owner != 0)
            .then(|| {
                self.shown
                    .iter()
                    .find(|(&id, s)| id < PREFERENCES_WINDOW && present::handle(&s.window) == owner)
                    .map(|(&id, _)| id)
            })
            .flatten()
            .filter(|old| !frames.iter().any(|(fid, _)| fid == old));
        if let Some(old_id) = old_main {
            self.rekey_shown(old_id, new_main);
        }
    }

    /// When a subset splits out of a docked cluster during a drag and happens to carry the old
    /// cluster's lowest member id (e.g. pulling EQ `3` off Playlist `5`), hands the existing OS
    /// window over to the stationary host cluster instead of the moving window. That keeps the
    /// stationary window from flashing away and ensures the detached window is created fresh at
    /// its exact size rather than moving an unshrunk wider backing buffer across the screen.
    fn rekey_split_host(
        &mut self,
        main: Option<u32>,
        frames: &[(u32, Area)],
        old_members: &HashMap<u32, (u32, Area)>,
    ) {
        if self.split_out.is_empty() {
            return;
        }
        let pairs: Vec<(u32, u32)> = self
            .split_out
            .iter()
            .copied()
            .filter(|&old_gid| Some(old_gid) != main && self.shown.contains_key(&old_gid))
            .filter_map(|old_gid| {
                let host_gid = frames.iter().map(|(fid, _)| *fid).find(|&fid| {
                    fid != old_gid
                        && !self.split_out.contains(&fid)
                        && !self.shown.contains_key(&fid)
                        && old_members.get(&fid).is_some_and(|(g, _)| *g == old_gid)
                })?;
                Some((old_gid, host_gid))
            })
            .collect();
        for (old_gid, host_gid) in pairs {
            self.rekey_shown(old_gid, host_gid);
        }
    }

    /// Composites and presents each cluster's pixels, and makes new windows visible.
    fn paint_clusters(&mut self, main: Option<u32>) {
        let Some(app) = self.app.as_ref() else {
            return;
        };
        let views = app.windows();
        let sources: Vec<Source<'_>> = views.iter().map(Source::from_view).collect();
        let mut clusters = self.cluster_views(&sources, main);
        // paint and map brand-new OS windows (e.g. a newly detached Playlist) before shrinking
        // already-visible clusters. On X11, newly mapped windows stay at opacity 0 until their
        // first `RedrawRequested` (`Expose`) paints real pixels, and shrinking hosts hold their
        // old frame until then so there is neither a blank gap nor a black flash on detach.
        clusters.sort_by_key(|c| self.shown.get(&c.id).is_some_and(|s| s.visible));
        let mut any_staging = self.shown.values().any(|s| s.staging.is_some());
        for cluster in &clusters {
            let Some(shown) = self.shown.get_mut(&cluster.id) else {
                continue;
            };
            let shrinking = shown.visible
                && (cluster.frame.w < shown.frame.w || cluster.frame.h < shown.frame.h);
            if any_staging && shrinking {
                continue;
            }
            let frame = cluster.frame;
            let faded = shown.opacity != cluster.opacity;
            shown.opacity = cluster.opacity;
            let stage_now = !shown.visible && present::x11() && !shown.passive;
            if stage_now {
                shown.staging = Some(Instant::now());
                shown.surface.hide_until_painted();
                any_staging = true;
            }
            let target_opacity = if shown.staging.is_some() {
                0
            } else {
                cluster.opacity
            };
            if let Some(draw) = shown.composite.update(cluster, &sources) {
                let pixels = shown.composite.pixels(cluster, &sources);
                shown.surface.show(
                    pixels,
                    draw.w,
                    draw.h,
                    cluster.zoom,
                    draw.changed,
                    frame,
                    target_opacity,
                );
                shown.frame = frame;
            } else if shown.frame != cluster.frame {
                shown.surface.place(cluster.frame);
                shown.frame = cluster.frame;
            } else if faded && shown.visible && shown.staging.is_none() {
                shown.surface.update(frame, cluster.opacity);
            }
            if !shown.visible {
                if shown.passive {
                    present::show_passive(&shown.window);
                } else {
                    shown.window.set_visible(true);
                }
                shown.visible = true;
                if shown.staging.is_none() {
                    shown.surface.update(frame, cluster.opacity);
                }
                if cluster
                    .members
                    .iter()
                    .any(|&i| app.takes_text(sources[i].id))
                {
                    present::give_keys(&shown.window);
                }
            }
        }
    }

    /// Drops OS windows whose group went away. On X11, a detached skin window that was just
    /// absorbed into a growing docked cluster is held briefly until the host finishes its
    /// async resize so the merged pixels paint underneath before the old window disappears.
    fn retire_gone(&mut self, frames: &[(u32, Area)], old_sizes: &[(u32, (i32, i32))]) {
        let gone: Vec<u32> = self
            .shown
            .keys()
            .copied()
            .filter(|id| !frames.iter().any(|(frame_id, _)| frame_id == id))
            .collect();
        self.ids.retain(|_, id| frames.iter().any(|(f, _)| f == id));
        for id in gone {
            let Some(shown) = self.shown.remove(&id) else {
                continue;
            };
            let absorbed_by = present::x11()
                .then(|| (id < PREFERENCES_WINDOW).then_some(id))
                .flatten()
                .and_then(|id| self.members.get(&id).map(|(group, _)| *group))
                .filter(|group| self.shown.contains_key(group))
                .map(|group| {
                    let old = old_sizes
                        .iter()
                        .find(|(oid, _)| *oid == group)
                        .map(|(_, s)| *s);
                    let now = frames
                        .iter()
                        .find(|(fid, _)| *fid == group)
                        .map(|(_, f)| (f.w, f.h));
                    let resized = old.is_some() && now.is_some() && old != now;
                    (group, resized)
                });
            if let Some((group, resized)) = absorbed_by {
                // make the retiring overlay click-through so rapid follow-up clicks reach the
                // merged host underneath; hold it until 2 compositor frames after the host
                // finishes resizing (or RETIRE_GRACE if the bounding box stayed the same size)
                let _ = shown.window.set_cursor_hittest(false);
                let now = Instant::now();
                self.retiring.push(Retiring {
                    host: group,
                    retired_at: now,
                    ready_at: (!resized).then_some(now),
                    shown,
                });
            }
        }
    }

    /// Moves the windows to their frames, the main window first. Where the system moves a
    /// group's other windows along with the main one, as the Mac does, a window the engine
    /// does not move along is let go of before the move; `apply` takes it back after it.
    fn place(&mut self, frames: &[(u32, Area)], main: Option<u32>) {
        let lead = main.and_then(|id| self.shown.get(&id));
        let to = frames.iter().find(|(id, _)| Some(*id) == main);
        let mut moved = false;
        if let (Some(lead), Some((_, to))) = (lead, to) {
            let (dx, dy) = (to.x - lead.frame.x, to.y - lead.frame.y);
            moved = (dx, dy) != (0, 0);
            let lead = present::handle(&lead.window);
            for (id, frame) in frames {
                let Some(shown) = self.shown.get(id).filter(|_| Some(*id) != main) else {
                    continue;
                };
                let along = shown.frame.moved(dx, dy);
                if moved && (frame.x, frame.y) != (along.x, along.y) {
                    present::let_go(lead, present::handle(&shown.window));
                }
            }
        }
        let mut order: Vec<&(u32, Area)> = frames.iter().collect();
        order.sort_by_key(|(id, _)| Some(*id) != main);
        for (id, frame) in order {
            let Some(shown) = self.shown.get_mut(id).filter(|shown| shown.visible) else {
                continue;
            };
            // when the main window moved, again for one that went along with it: it is
            // there already. Skip windows whose size is changing so `paint_clusters` updates
            // their size first (avoiding a false WM edge clamp against the old larger width).
            let resizing = (shown.frame.w, shown.frame.h) != (frame.w, frame.h);
            if !resizing && (moved || (shown.frame.x, shown.frame.y) != (frame.x, frame.y)) {
                shown.surface.place(*frame);
                (shown.frame.x, shown.frame.y) = (frame.x, frame.y);
            }
        }
    }

    /// Gives the system every window's pixels again, as they are.
    pub(super) fn update_all(&mut self) {
        for shown in self.shown.values_mut() {
            let opacity = if shown.staging.is_some() {
                0
            } else {
                shown.opacity
            };
            shown.surface.update(shown.frame, opacity);
        }
    }

    /// Shifts group `id` (its `Shown` frame, cached member frames, and `app` coordinates) to
    /// `(nx, ny)` when the window manager moved or clamped it externally. Returns whether it moved.
    pub(super) fn sync_group_move(&mut self, id: u32, nx: i32, ny: i32) -> bool {
        let Some(shown) = self.shown.get_mut(&id) else {
            return false;
        };
        let (dx, dy) = (nx - shown.frame.x, ny - shown.frame.y);
        if (dx, dy) == (0, 0) {
            return false;
        }
        shown.frame.x = nx;
        shown.frame.y = ny;
        shown.surface.note_moved(nx, ny);
        let mut ids = Vec::new();
        for (&mid, (group, frame)) in &mut self.members {
            if *group == id {
                frame.x += dx;
                frame.y += dy;
                ids.push(mid);
            }
        }
        if let Some(app) = self.app.as_mut() {
            app.guarded((), |app| app.moved_by(&ids, dx, dy));
        }
        true
    }

    /// On X11/`XWayland`, if the window manager clamped a window to `_NET_WORKAREA` while it
    /// was dragged past a screen edge, reconciles `app` and `shown.frame` to the real OS
    /// position on release so subsequent clicks and drags stay pixel-accurate.
    pub(super) fn reconcile_clamped(&mut self, event_loop: &ActiveEventLoop) {
        let Some(screens) = self.app.as_ref().map(|app| app.screens().to_vec()) else {
            return;
        };
        let shifts: Vec<(u32, i32, i32)> = self
            .shown
            .iter()
            .filter_map(|(&id, shown)| {
                let (nx, ny) = shown.os_pos.filter(|_| shown.visible)?;
                ((nx, ny) != (shown.frame.x, shown.frame.y)
                    && outside_work_area(shown.frame, &screens))
                .then_some((id, nx, ny))
            })
            .collect();
        if shifts.is_empty() {
            return;
        }
        for (id, nx, ny) in shifts {
            self.sync_group_move(id, nx, ny);
        }
        self.stale = true;
        self.pump(event_loop, false);
    }

    /// Handles `WindowEvent::Moved` for group `id`: records the OS position, and when an X11
    /// window manager clamps or moves a window outside an active drag (startup placement,
    /// `Super+Drag`, or post-release clamp), keeps `shown.frame` and `app` aligned with it.
    pub(super) fn window_moved(&mut self, id: u32, pos: PhysicalPosition<i32>) {
        let density = self
            .shown
            .get(&id)
            .map_or(1.0, |shown| present::density(shown.window.scale_factor()));
        let nx = (f64::from(pos.x) / density).round() as i32;
        let ny = (f64::from(pos.y) / density).round() as i32;
        let Some(shown) = self.shown.get_mut(&id) else {
            return;
        };
        shown.os_pos = Some((nx, ny));
        if present::x11() && !self.pressed {
            self.sync_group_move(id, nx, ny);
        }
    }

    /// The skin's currently focused logical window id, if any.
    fn skin_focused(&mut self) -> Option<u32> {
        self.app
            .as_mut()
            .and_then(App::skin)
            .and_then(|skin| skin.runtime.focused_window())
            .map(|w| w.0)
    }

    /// After releasing a dragged window, ensures keyboard focus rests on the OS window that
    /// now hosts the dragged window (for skin windows, whichever cluster holds `walkit`'s
    /// focused logical window; for app-owned panels/dialogs, that window itself) without
    /// stealing focus back to `main`.
    pub(super) fn restore_drag_focus(&mut self, dragged_group: u32) {
        let (logical, group) = if dragged_group < PREFERENCES_WINDOW {
            let Some(logical) = self.skin_focused() else {
                return;
            };
            let Some(group) = self.group_of(logical) else {
                return;
            };
            (logical, group)
        } else {
            (dragged_group, dragged_group)
        };
        if let Some(shown) = self.shown.get(&group).filter(|s| s.visible) {
            present::give_keys(&shown.window);
            self.focused = Some(logical);
        }
    }

    /// Re-applies `XShape`, target position, and pixels once an async X11/`XWayland` resize
    /// completes, and starts the short post-resize grace timer for any retiring overlay.
    pub(super) fn window_resized(&mut self, id: u32) {
        if let Some(shown) = self.shown.get_mut(&id).filter(|shown| shown.visible) {
            if present::x11() && shown.os_pos != Some((shown.frame.x, shown.frame.y)) {
                shown.surface.re_place(shown.frame);
            }
            let opacity = if shown.staging.is_some() {
                0
            } else {
                shown.opacity
            };
            shown.surface.resized(shown.frame, opacity);
        }
        let now = Instant::now();
        for retiring in &mut self.retiring {
            if retiring.host == id && retiring.ready_at.is_none() {
                retiring.ready_at = Some(now);
            }
        }
    }

    /// Updates focus for group `id`, preserving `walkit`'s focused logical window when it is
    /// already a member of cluster `id` (e.g. after attaching Playlist/EQ to Main+EQ or
    /// switching back to the app) and ignoring WM focus bounces to another OS window mid-drag.
    pub(super) fn focus_changed(&mut self, event_loop: &ActiveEventLoop, id: u32, focused: bool) {
        if focused {
            if self.pressed {
                self.focused = if id < PREFERENCES_WINDOW {
                    self.skin_focused().or(Some(id))
                } else {
                    Some(id)
                };
                return;
            }
            let skin_focused = (id < PREFERENCES_WINDOW)
                .then(|| self.skin_focused())
                .flatten()
                .filter(|&f| self.group_of(f) == Some(id));
            if let Some(logical) = skin_focused {
                self.focused = Some(logical);
            } else if self.focused.and_then(|f| self.group_of(f)) != Some(id) {
                self.focused = Some(id);
                if let Some(app) = self.app.as_mut() {
                    app.guarded((), |app| app.focus(id));
                }
            }
            self.pump(event_loop, false);
            return;
        }
        if self.focused == Some(id) || self.focused.and_then(|f| self.group_of(f)) == Some(id) {
            self.focused = None;
        }
    }
}
