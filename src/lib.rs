//! Bottom sheets for [rustcanvas](https://github.com/trmquang93/rustcanvas) apps: detents, a spring, drag to dismiss,
//! and a second sheet stacked or floating over the first.
//!
//! [`Sheets`] is a value in the app state. The app calls [`present`](Sheets::present) from `update`, [`draw`](Sheets::draw)
//! at the end of `view`, [`gesture`](Sheets::gesture) from `on_gesture` and [`tick`](Sheets::tick) from `tick`. `Id` is the
//! app's own type that names a sheet; each sheet's contents are drawn by the closure given to `draw`.

use rustcanvas::theme::with_alpha;
use rustcanvas::{Cx, DrawCmd, GestureEvent, Kinds, Rect, Ui};
use rustcanvas_motion::{Follow, Spring};

/// Gesture id of a sheet's drag handle.
pub const SHEET_DRAG: &str = "sheet_drag";
/// Gesture id of the upper sheet: a drag down anywhere on it that no list or wheel takes.
pub const OVER_DRAG: &str = "sheet_over";

/// The sheet's spring when it opens, snaps to a detent or is dismissed.
pub const SPRING_SHEET: Spring = Spring::new(0.42, 0.9);
/// The spring of a sheet over a sheet, up and down.
pub const SPRING_OVER: Spring = Spring::new(0.32, 1.0);

/// Margin of a medium, large or floating sheet to the screen's sides (a page or stacked sheet has none).
pub const SHEET_INSET: f32 = 8.0;
/// Corner radius of the sheet.
pub const SHEET_RADIUS: f32 = 44.0;
/// Corner radius of a sheet over a sheet.
pub const OVER_RADIUS: f32 = 38.0;

/// Top of a medium sheet, as a fraction of the screen height.
const MEDIUM_TOP: f32 = 0.472;
const LARGE_TOP_GAP: f32 = 56.0;
const PAGE_TOP: f32 = 59.0;
/// Dimming behind a presented sheet.
const SHEET_DIM: f32 = 0.2;
/// The stacked detent's top under the covered sheet's.
const STACKED_GAP: f32 = 10.0;
/// The floating detent's top as a fraction of the screen height.
const FLOATING_TOP: f32 = 0.4764;
/// How much narrower the covered sheet gets behind a stacked one, both sides together.
const RECEDE: f32 = 56.0;
/// The covered sheet is dimmed this much more.
const COVERED_DIM: f32 = 0.12;

/// The heights a sheet rests at (SwiftUI `presentationDetents`). Positions are iOS points from the top of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detent {
    /// A little under half of the screen.
    Medium,
    /// Near the top, or at the top inset if that is lower.
    Large,
    /// Edge to edge, its top at the status bar, with no drag indicator. A tap in its top strip reaches the buttons there:
    /// only a finger that moves drags it.
    Page,
    /// The large detent of a sheet over a sheet: a little under the one it covers, which shrinks behind it.
    Stacked,
    /// The medium detent of a sheet over a sheet: floating, inset from the sides and the bottom.
    Floating,
}

/// What a frosted-glass surface is painted with (`Ui::backdrop`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glass {
    /// Painted over the blurred content.
    pub tint: u32,
    /// The 1 pt rim.
    pub edge: u32,
    /// What a host without blur paints instead.
    pub fallback: u32,
}

/// The ground of a sheet, as ARGB colours for the light and the dark theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    /// One colour, alpha included.
    Solid { light: u32, dark: u32 },
    /// What is behind shows through, blurred.
    Glass { light: Glass, dark: Glass },
}

impl Surface {
    /// The iOS grouped background, a little see-through.
    pub const GROUPED: Surface = Surface::Solid {
        light: 0xF5F2F2F7,
        dark: 0xF52C2C2E,
    };
    /// White, or the iOS elevated dark ground.
    pub const PLAIN: Surface = Surface::Solid {
        light: 0xFFFFFFFF,
        dark: 0xFF1C1C1E,
    };
    /// Frosted glass.
    pub const GLASS: Surface = Surface::Glass {
        light: Glass {
            tint: 0xD8F0F0F0,
            edge: 0x40808080,
            fallback: 0xFFF0EFF0,
        },
        dark: Glass {
            tint: 0xE02C2C2E,
            edge: 0x40FFFFFF,
            fallback: 0xFF2C2C2E,
        },
    };
}

/// How one sheet looks and where it rests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SheetStyle {
    /// The detents the sheet offers, lowest first; it opens at the first. Must not be empty.
    pub detents: &'static [Detent],
    pub surface: Surface,
}

/// The app's actions for the taps a sheet takes.
#[derive(Clone, Copy, Debug)]
pub struct SheetActions<'a, A> {
    /// A tap on the dim behind the sheet: usually [`Sheets::dismiss`].
    pub dim: A,
    /// A tap on a sheet itself, so that it does not reach the dim. The app does nothing with it.
    pub keep: A,
    /// A tap outside the upper sheet: usually [`Sheets::dismiss_over`].
    pub over_dim: A,
    /// Accessibility label of both dim areas, e.g. "Close".
    pub dim_label: &'a str,
}

/// What [`Sheets::gesture`] did with an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetOutcome<Id> {
    /// Not a sheet's event.
    Ignored,
    /// The sheet followed the finger, or was let go and is settling at a detent.
    Moved,
    /// The sheet was let go low or fast enough and is on its way out.
    Dismissed(Id),
}

#[derive(Clone, Debug)]
struct Sheet<Id> {
    id: Id,
    style: SheetStyle,
    /// Top edge (screen y) through the spring.
    top: Follow,
    /// Detent the sheet rests at.
    at: Detent,
    /// Where the top was when the finger grabbed it.
    grab: Option<f32>,
    closing: bool,
}

impl<Id> Sheet<Id> {
    fn new(id: Id, style: SheetStyle, spring: Spring, now: u64, view: Rect) -> Self {
        let at = style.detents[0];
        let mut top = Follow::at_rest(view.h, spring);
        top.retarget(now, detent_top(at, view));
        Sheet {
            id,
            style,
            top,
            at,
            grab: None,
            closing: false,
        }
    }

    fn close(&mut self, now: u64, view: Rect) {
        self.closing = true;
        self.top.retarget(now, view.h);
    }

    /// 0 when the sheet is below the screen, 1 at its lowest detent or higher.
    fn shown(&self, top: f32, view: Rect) -> f32 {
        ((view.h - top) / (view.h - detent_top(self.style.detents[0], view)).max(1.0))
            .clamp(0.0, 1.0)
    }
}

/// Top edge (screen y) of a sheet resting at `d` on the screen `view`.
pub fn detent_top(d: Detent, view: Rect) -> f32 {
    match d {
        Detent::Medium => view.h * MEDIUM_TOP,
        Detent::Large => LARGE_TOP_GAP.max(view.y),
        Detent::Page => PAGE_TOP.max(view.y),
        Detent::Stacked => PAGE_TOP.max(view.y) + STACKED_GAP,
        Detent::Floating => view.h * FLOATING_TOP,
    }
}

/// Which detent to settle at for a release at `top` with speed `vy` (points per second, positive = down), or None to
/// dismiss. The release is projected 0.25 s ahead; below the lowest detent (the first) by more than a third of the gap to
/// the screen bottom it dismisses.
pub fn settle(detents: &[Detent], top: f32, vy: f32, view: Rect) -> Option<Detent> {
    let projected = top + vy * 0.25;
    let lowest = *detents.first()?;
    let low_top = detent_top(lowest, view);
    if projected > low_top + (view.h - low_top) / 3.0 {
        return None;
    }
    detents.iter().copied().min_by(|a, b| {
        let da = (detent_top(*a, view) - projected).abs();
        let db = (detent_top(*b, view) - projected).abs();
        da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
    })
}

/// The open sheet and, optionally, the one over it.
#[derive(Clone, Debug)]
pub struct Sheets<Id> {
    sheet: Option<Sheet<Id>>,
    over: Option<Sheet<Id>>,
}

impl<Id> Default for Sheets<Id> {
    fn default() -> Self {
        Sheets {
            sheet: None,
            over: None,
        }
    }
}

impl<Id: Copy + PartialEq> Sheets<Id> {
    /// Brings sheet `id` up from the bottom of `view`. It replaces the open sheet and drops the one over it.
    ///
    /// The sheet moves only while the host draws: ask for frames until [`rest_at`](Sheets::rest_at).
    ///
    /// # Panics
    /// If `style.detents` is empty.
    pub fn present(&mut self, id: Id, style: SheetStyle, now: u64, view: Rect) {
        self.over = None;
        self.sheet = Some(Sheet::new(id, style, SPRING_SHEET, now, view));
    }

    /// Brings sheet `id` up over the open one. It is drawn only while there is a sheet under it.
    ///
    /// # Panics
    /// If `style.detents` is empty.
    pub fn present_over(&mut self, id: Id, style: SheetStyle, now: u64, view: Rect) {
        self.over = Some(Sheet::new(id, style, SPRING_OVER, now, view));
    }

    /// Sends the sheet down and drops the one over it at once.
    pub fn dismiss(&mut self, now: u64, view: Rect) {
        self.over = None;
        if let Some(s) = self.sheet.as_mut() {
            s.close(now, view);
        }
    }

    /// Sends the upper sheet down.
    pub fn dismiss_over(&mut self, now: u64, view: Rect) {
        if let Some(s) = self.over.as_mut() {
            s.close(now, view);
        }
    }

    /// The sheet on screen, also while it is leaving.
    pub fn id(&self) -> Option<Id> {
        self.sheet.as_ref().map(|s| s.id)
    }

    /// The upper sheet on screen, also while it is leaving.
    pub fn over_id(&self) -> Option<Id> {
        self.over.as_ref().map(|s| s.id)
    }

    /// Sheet `id` is up (not the upper one) and not on its way out.
    pub fn is_open(&self, id: Id) -> bool {
        self.sheet
            .as_ref()
            .is_some_and(|s| s.id == id && !s.closing)
    }

    /// When the sheet, and the one over it, come to rest (0 with no sheet).
    pub fn rest_at(&self) -> u64 {
        [&self.sheet, &self.over]
            .into_iter()
            .flatten()
            .map(|s| s.top.end())
            .max()
            .unwrap_or(0)
    }

    /// Drops a sheet that has finished leaving the screen.
    pub fn tick(&mut self, now: u64) {
        if self
            .over
            .as_ref()
            .is_some_and(|s| s.closing && s.top.settled(now))
        {
            self.over = None;
        }
        if self
            .sheet
            .as_ref()
            .is_some_and(|s| s.closing && s.top.settled(now))
        {
            self.sheet = None;
        }
    }

    /// A gesture event of [`SHEET_DRAG`] or [`OVER_DRAG`] (any other `id` is ignored). `view` is the screen the sheet
    /// was drawn on (`ui.viewport`). A sheet follows the finger one to one and resists like a rubber band above its
    /// highest detent.
    pub fn gesture(
        &mut self,
        id: &str,
        event: GestureEvent,
        cx: &mut Cx,
        view: Rect,
    ) -> SheetOutcome<Id> {
        let over = match id {
            SHEET_DRAG => false,
            OVER_DRAG => true,
            _ => return SheetOutcome::Ignored,
        };
        let now = cx.now;
        let Some(s) = (if over {
            self.over.as_mut()
        } else {
            self.sheet.as_mut()
        }) else {
            return SheetOutcome::Ignored;
        };
        match event {
            GestureEvent::DragStart { .. } => {
                s.grab = Some(s.top.value(now));
                SheetOutcome::Moved
            }
            GestureEvent::DragMove { dy, .. } => {
                let Some(base) = s.grab else {
                    return SheetOutcome::Ignored;
                };
                let highest = if over {
                    s.at
                } else {
                    *s.style.detents.last().unwrap_or(&Detent::Large)
                };
                let high = detent_top(highest, view);
                let raw = base + dy;
                let y = if raw < high {
                    high - (high - raw) * 0.25
                } else {
                    raw
                };
                let v = s.top.velocity(now);
                s.top.set(now, y, v, y);
                SheetOutcome::Moved
            }
            GestureEvent::DragEnd { vy, .. } => {
                let Some(_) = s.grab.take() else {
                    return SheetOutcome::Ignored;
                };
                let top = s.top.value(now);
                // the event's speed is in points per ms
                let stays = settle(s.style.detents, top, vy * 1000.0, view);
                s.top.set(
                    now,
                    top,
                    vy * 1000.0,
                    stays.map_or(view.h, |d| detent_top(d, view)),
                );
                cx.animate(s.top.end().saturating_sub(now) as f32);
                match stays {
                    Some(d) => {
                        s.at = d;
                        SheetOutcome::Moved
                    }
                    None => {
                        s.closing = true;
                        SheetOutcome::Dismissed(s.id)
                    }
                }
            }
            _ => SheetOutcome::Ignored,
        }
    }

    /// Draws the open sheet, and the one over it, on top of what is already drawn. `content` is called with the sheet's id
    /// and its area: under the drag handle for the lower sheet, the whole (clipped) frame for the upper one.
    pub fn draw<A: Clone + PartialEq>(
        &self,
        ui: &mut Ui<A>,
        act: SheetActions<A>,
        content: impl Fn(&mut Ui<A>, Id, Rect),
    ) {
        let Some(s) = self.sheet.as_ref() else { return };
        let view = ui.viewport;
        let top = s.top.value(ui.now).clamp(0.0, view.h);
        if !s.top.settled(ui.now) {
            ui.animate_until(s.top.end());
        }
        ui.fill(
            view,
            0.0,
            with_alpha(0xFF000000, SHEET_DIM * s.shown(top, view)),
        );
        // everything of this sheet from here on moves back, and is untouchable, while another sheet is over it
        let (card, under) = (ui.mark(), ui.snapshot());
        if !s.closing {
            ui.hit_labeled(view, act.dim_label, act.dim.clone());
        }
        let page = s.style.detents[0] == Detent::Page;
        let inset = if page { 0.0 } else { SHEET_INSET };
        let body = Rect::new(
            view.x + inset,
            top,
            view.w - 2.0 * inset,
            (view.h - top - inset).max(0.0),
        );
        paint(ui, body, SHEET_RADIUS, s.style.surface);
        if !page {
            ui.fill(
                Rect::new(body.x + (body.w - 36.0) / 2.0, body.y + 5.0, 36.0, 5.0),
                2.5,
                with_alpha(0xFF8E8E93, 0.6),
            );
        }
        // a tap on the sheet itself must not reach the dim behind it
        ui.hit(body, act.keep.clone());
        // a page sheet has buttons in this strip: only a finger that moves may drag it
        ui.gesture(
            SHEET_DRAG,
            Rect::new(body.x, body.y, body.w, 44.0),
            if page { Kinds::DRAG } else { Kinds::GRAB },
        );
        content(
            ui,
            s.id,
            Rect::new(body.x, body.y + 20.0, body.w, (body.h - 20.0).max(0.0)),
        );
        if let Some(o) = self.over.as_ref() {
            if !o.closing {
                ui.inert_since(under);
            }
            draw_over(ui, o, &act, card, body, content);
        }
    }
}

fn paint<A: Clone + PartialEq>(ui: &mut Ui<A>, body: Rect, radius: f32, surface: Surface) {
    let dark = ui.theme.dark;
    match surface {
        Surface::Solid { light, dark: night } => {
            ui.fill(body, radius, if dark { night } else { light })
        }
        Surface::Glass { light, dark: night } => {
            let g = if dark { night } else { light };
            ui.backdrop(body, radius, 18.0, g.tint, g.edge, g.fallback);
        }
    }
}

/// Draws the upper sheet: the covered one (drawn since `card`, its frame `below`) shrinks and dims, then the surface, then
/// `content` with the sheet's whole frame.
fn draw_over<A: Clone + PartialEq, Id: Copy>(
    ui: &mut Ui<A>,
    s: &Sheet<Id>,
    act: &SheetActions<A>,
    card: usize,
    below: Rect,
    content: impl FnOnce(&mut Ui<A>, Id, Rect),
) {
    let view = ui.viewport;
    let top = s.top.value(ui.now).clamp(0.0, view.h);
    if !s.top.settled(ui.now) {
        ui.animate_until(s.top.end());
    }
    let shown = s.shown(top, view);
    let floating = s.style.detents[0] == Detent::Floating;
    let k = if floating {
        1.0
    } else {
        1.0 - RECEDE * shown / view.w.max(1.0)
    };
    let pivot = (below.x + below.w / 2.0, below.y);
    scale_since(ui, card, pivot, k);
    let covered = Rect::new(
        pivot.0 - below.w * k / 2.0,
        below.y,
        below.w * k,
        below.h * k,
    );
    ui.fill(
        covered,
        SHEET_RADIUS * k,
        with_alpha(0xFF000000, COVERED_DIM * shown),
    );
    if !s.closing {
        ui.hit_labeled(view, act.dim_label, act.over_dim.clone());
    }
    // a floating sheet keeps its margins all the way
    let inset = if floating { SHEET_INSET } else { 0.0 };
    let body = Rect::new(
        view.x + inset,
        top,
        view.w - 2.0 * inset,
        (view.h - top - inset).max(0.0),
    );
    let rest_h = view.h - detent_top(s.style.detents[0], view) - inset;
    let body = Rect::new(
        body.x,
        body.y,
        body.w,
        if s.closing {
            rest_h
        } else {
            body.h.max(rest_h.min(body.h))
        },
    );
    let mark = ui.snapshot();
    paint(ui, body, OVER_RADIUS, s.style.surface);
    ui.hit(body, act.keep.clone());
    ui.gesture(OVER_DRAG, body, Kinds::DRAG);
    ui.cmds.push(DrawCmd::PushClip {
        x: body.x,
        y: body.y,
        w: body.w,
        h: body.h,
    });
    content(ui, s.id, body);
    ui.cmds.push(DrawCmd::PopClip);
    if s.closing {
        ui.inert_since(mark);
    }
}

/// Scales everything drawn since `mark` by `k` about `pivot`. Hit regions are not touched (what is scaled here is inert).
fn scale_since<A>(ui: &mut Ui<A>, mark: usize, pivot: (f32, f32), k: f32) {
    use DrawCmd as C;
    let px = |x: f32| pivot.0 + (x - pivot.0) * k;
    let py = |y: f32| pivot.1 + (y - pivot.1) * k;
    for c in &mut ui.cmds[mark..] {
        match c {
            C::RoundRect {
                x, y, w, h, radius, ..
            }
            | C::Backdrop {
                x, y, w, h, radius, ..
            } => {
                (*x, *y, *w, *h, *radius) = (px(*x), py(*y), *w * k, *h * k, *radius * k);
            }
            C::Text {
                x, y, w, h, size, ..
            } => {
                (*x, *y, *w, *h, *size) = (px(*x), py(*y), *w * k, *h * k, *size * k);
            }
            C::Image { x, y, w, h, .. }
            | C::Sprite { x, y, w, h, .. }
            | C::PushClip { x, y, w, h } => {
                (*x, *y, *w, *h) = (px(*x), py(*y), *w * k, *h * k);
            }
            C::Line {
                x1,
                y1,
                x2,
                y2,
                width,
                ..
            } => {
                (*x1, *y1, *x2, *y2, *width) = (px(*x1), py(*y1), px(*x2), py(*y2), *width * k);
            }
            C::PopClip => {}
        }
    }
}

#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

#[cfg(test)]
mod tests;
