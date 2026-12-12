use super::*;
use rustcanvas::gesture::GestureInfo;
use rustcanvas::theme::Theme;
use rustcanvas::Insets;

const VIEW: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 400.0,
    h: 800.0,
};
const DETENTS: SheetStyle = SheetStyle {
    detents: &[Detent::Medium, Detent::Large],
    surface: Surface::GROUPED,
};
const PAGE: SheetStyle = SheetStyle {
    detents: &[Detent::Page],
    surface: Surface::PLAIN,
};
const STACKED: SheetStyle = SheetStyle {
    detents: &[Detent::Stacked],
    surface: Surface::PLAIN,
};
const FLOATING: SheetStyle = SheetStyle {
    detents: &[Detent::Floating],
    surface: Surface::GLASS,
};

#[derive(Clone, Debug, PartialEq)]
enum Act {
    Dim,
    Keep,
    OverDim,
    Button(u8),
}

fn draw(s: &Sheets<u8>, now: u64, dark: bool) -> Ui<Act> {
    let insets = Insets {
        top: 59.0,
        left: 0.0,
        bottom: 34.0,
        right: 0.0,
    };
    let mut ui = Ui::new(VIEW.w, VIEW.h, insets, Theme::new(dark), now, None);
    let act = SheetActions {
        dim: Act::Dim,
        keep: Act::Keep,
        over_dim: Act::OverDim,
        dim_label: "Close",
    };
    s.draw(&mut ui, act, |ui, id, r| {
        ui.hit(Rect::new(r.x, r.y, 10.0, 10.0), Act::Button(id))
    });
    ui
}

fn region(ui: &Ui<Act>, id: &str) -> Option<GestureInfo> {
    ui.gestures.iter().find(|g| g.id == id).cloned()
}

fn acts(ui: &Ui<Act>) -> Vec<Act> {
    ui.nodes
        .iter()
        .filter_map(|n| match &n.target {
            Some(rustcanvas::Target::Action(a)) => Some(a.clone()),
            _ => None,
        })
        .collect()
}

/// A finger on `id` that travels `dy` from `now` and lets go at `vy` points per ms.
fn drag(s: &mut Sheets<u8>, id: &str, now: u64, dy: f32, vy: f32) -> SheetOutcome<u8> {
    let mut cx = Cx::new(now);
    assert_eq!(
        s.gesture(
            id,
            GestureEvent::DragStart { x: 0.0, y: 0.0 },
            &mut cx,
            VIEW
        ),
        SheetOutcome::Moved
    );
    assert_eq!(
        s.gesture(
            id,
            GestureEvent::DragMove {
                x: 0.0,
                y: dy,
                dx: 0.0,
                dy
            },
            &mut cx,
            VIEW
        ),
        SheetOutcome::Moved
    );
    s.gesture(
        id,
        GestureEvent::DragEnd {
            x: 0.0,
            y: dy,
            vx: 0.0,
            vy,
        },
        &mut cx,
        VIEW,
    )
}

fn resting(style: SheetStyle) -> Sheets<u8> {
    let mut s = Sheets::default();
    s.present(1, style, 0, VIEW);
    s
}

#[test]
fn detents_rest_where_ios_puts_them() {
    assert_eq!(detent_top(Detent::Medium, VIEW), 800.0 * 0.472);
    assert_eq!(detent_top(Detent::Large, VIEW), 56.0);
    assert_eq!(detent_top(Detent::Page, VIEW), 59.0);
    assert_eq!(detent_top(Detent::Stacked, VIEW), 69.0);
    assert_eq!(detent_top(Detent::Floating, VIEW), 800.0 * 0.4764);
}

#[test]
fn a_release_goes_to_the_nearest_detent_or_dismisses() {
    let d = DETENTS.detents;
    assert_eq!(settle(d, 150.0, 0.0, VIEW), Some(Detent::Large));
    assert_eq!(settle(d, 320.0, 0.0, VIEW), Some(Detent::Medium));
    // the speed carries the release on: 250 points a quarter second further down or up
    assert_eq!(settle(d, 150.0, 1000.0, VIEW), Some(Detent::Medium));
    assert_eq!(settle(d, 320.0, -1000.0, VIEW), Some(Detent::Large));
    // dismisses past a third of what is left under the lowest detent
    let low = detent_top(Detent::Medium, VIEW);
    let limit = low + (800.0 - low) / 3.0;
    assert_eq!(settle(d, limit - 1.0, 0.0, VIEW), Some(Detent::Medium));
    assert_eq!(settle(d, limit + 1.0, 0.0, VIEW), None);
    assert_eq!(settle(&[], 0.0, 0.0, VIEW), None);
}

#[test]
fn a_sheet_comes_up_from_the_bottom_to_its_first_detent() {
    let s = resting(DETENTS);
    assert!(region(&draw(&s, 0, false), SHEET_DRAG).unwrap().rect.y > 799.0);
    let end = s.rest_at();
    assert!(end > 0);
    let ui = draw(&s, end, false);
    assert!(
        (region(&ui, SHEET_DRAG).unwrap().rect.y - detent_top(Detent::Medium, VIEW)).abs() < 1.0
    );
    assert_eq!(acts(&ui), [Act::Dim, Act::Keep, Act::Button(1)]);
    assert_eq!(ui.nodes[0].label.as_deref(), Some("Close"));
    assert!(s.is_open(1) && !s.is_open(2));
}

#[test]
fn a_drag_up_settles_large_and_resists_above_it() {
    let mut s = resting(DETENTS);
    let rest = s.rest_at();
    let mut cx = Cx::new(rest);
    s.gesture(
        SHEET_DRAG,
        GestureEvent::DragStart { x: 0.0, y: 0.0 },
        &mut cx,
        VIEW,
    );
    s.gesture(
        SHEET_DRAG,
        GestureEvent::DragMove {
            x: 0.0,
            y: 0.0,
            dx: 0.0,
            dy: -421.6,
        },
        &mut cx,
        VIEW,
    );
    // the finger asks for -44, a hundred above the large detent: a quarter of that is given
    let top = region(&draw(&s, rest, false), SHEET_DRAG).unwrap().rect.y;
    assert!((top - 31.0).abs() < 0.1, "{top}");
    assert_eq!(
        s.gesture(
            SHEET_DRAG,
            GestureEvent::DragEnd {
                x: 0.0,
                y: 0.0,
                vx: 0.0,
                vy: 0.0
            },
            &mut cx,
            VIEW
        ),
        SheetOutcome::Moved
    );
    let end = s.rest_at();
    assert!((region(&draw(&s, end, false), SHEET_DRAG).unwrap().rect.y - 56.0).abs() < 1.0);
}

#[test]
fn a_swipe_down_dismisses_and_tick_drops_the_sheet_once_it_is_gone() {
    let mut s = resting(DETENTS);
    let rest = s.rest_at();
    assert_eq!(
        drag(&mut s, SHEET_DRAG, rest, 100.0, 2.0),
        SheetOutcome::Dismissed(1)
    );
    assert!(!s.is_open(1));
    assert_eq!(s.id(), Some(1), "still on its way out");
    s.tick(rest + 1);
    assert_eq!(s.id(), Some(1));
    s.tick(s.rest_at());
    assert_eq!(s.id(), None);
}

#[test]
fn events_that_are_not_a_sheets_are_ignored() {
    let mut s = resting(DETENTS);
    let mut cx = Cx::new(0);
    let start = GestureEvent::DragStart { x: 0.0, y: 0.0 };
    assert_eq!(
        s.gesture("list", start, &mut cx, VIEW),
        SheetOutcome::Ignored
    );
    assert_eq!(
        s.gesture(OVER_DRAG, start, &mut cx, VIEW),
        SheetOutcome::Ignored,
        "no upper sheet"
    );
    let end = GestureEvent::DragEnd {
        x: 0.0,
        y: 0.0,
        vx: 0.0,
        vy: 9.0,
    };
    assert_eq!(
        s.gesture(SHEET_DRAG, end, &mut cx, VIEW),
        SheetOutcome::Ignored,
        "never grabbed"
    );
    assert!(s.is_open(1));
}

#[test]
fn a_page_sheet_is_edge_to_edge_with_no_indicator_and_only_drags() {
    let page = resting(PAGE);
    let ui = draw(&page, page.rest_at(), false);
    let handle = region(&ui, SHEET_DRAG).unwrap();
    assert_eq!((handle.rect.x, handle.rect.w), (0.0, 400.0));
    assert!(handle.kinds == Kinds::DRAG);
    let medium = resting(DETENTS);
    let other = draw(&medium, medium.rest_at(), false);
    let handle = region(&other, SHEET_DRAG).unwrap();
    assert_eq!(
        (handle.rect.x, handle.rect.w),
        (SHEET_INSET, 400.0 - 2.0 * SHEET_INSET)
    );
    assert!(handle.kinds == Kinds::GRAB);
    assert_eq!(other.cmds.len(), ui.cmds.len() + 1, "the indicator");
}

fn fills(ui: &Ui<Act>) -> Vec<u32> {
    ui.cmds
        .iter()
        .filter_map(|c| match c {
            DrawCmd::RoundRect { color, .. } => Some(*color),
            _ => None,
        })
        .collect()
}

#[test]
fn the_surface_follows_the_theme() {
    let s = resting(DETENTS);
    assert!(fills(&draw(&s, s.rest_at(), false)).contains(&0xF5F2F2F7));
    assert!(fills(&draw(&s, s.rest_at(), true)).contains(&0xF52C2C2E));
}

#[test]
fn the_upper_sheet_shrinks_and_silences_the_one_under_it() {
    let mut s = resting(PAGE);
    let t = s.rest_at();
    s.present_over(2, STACKED, t, VIEW);
    let ui = draw(&s, s.rest_at(), false);
    assert_eq!(acts(&ui), [Act::OverDim, Act::Keep, Act::Button(2)]);
    assert!(region(&ui, SHEET_DRAG).is_none());
    let top = region(&ui, OVER_DRAG).unwrap().rect.y;
    assert!(
        (top - detent_top(Detent::Stacked, VIEW)).abs() < 1.0,
        "{top}"
    );
    // the covered sheet's ground is 56 points narrower
    assert!(ui.cmds.iter().any(
        |c| matches!(c, DrawCmd::RoundRect { w, color: 0xFFFFFFFF, .. } if (*w - 344.0).abs() < 0.5)
    ));
}

#[test]
fn a_floating_sheet_is_glass_with_margins_and_leaves_the_one_under_it_as_it_is() {
    let mut s = resting(PAGE);
    let t = s.rest_at();
    s.present_over(3, FLOATING, t, VIEW);
    let ui = draw(&s, s.rest_at(), false);
    let r = region(&ui, OVER_DRAG).unwrap().rect;
    assert_eq!((r.x, r.w), (SHEET_INSET, 400.0 - 2.0 * SHEET_INSET));
    assert!(ui
        .cmds
        .iter()
        .any(|c| matches!(c, DrawCmd::Backdrop { .. })));
    assert!(ui
        .cmds
        .iter()
        .any(|c| matches!(c, DrawCmd::RoundRect { w, color: 0xFFFFFFFF, .. } if *w == 400.0)));
}

#[test]
fn a_swipe_down_on_the_upper_sheet_leaves_the_lower_one() {
    let mut s = resting(PAGE);
    let t = s.rest_at();
    s.present_over(2, STACKED, t, VIEW);
    let t = s.rest_at();
    assert_eq!(
        drag(&mut s, OVER_DRAG, t, 100.0, 0.0),
        SheetOutcome::Moved,
        "a short drag settles back"
    );
    let t = s.rest_at();
    assert_eq!(
        drag(&mut s, OVER_DRAG, t, 400.0, 0.0),
        SheetOutcome::Dismissed(2)
    );
    // while it leaves, the upper sheet is inert and the one under it answers again
    let ui = draw(&s, t + 1, false);
    assert!(region(&ui, OVER_DRAG).is_none() && region(&ui, SHEET_DRAG).is_some());
    s.tick(s.rest_at());
    assert_eq!((s.id(), s.over_id()), (Some(1), None));
}

#[test]
fn dismissing_or_replacing_the_sheet_drops_the_upper_one() {
    let mut s = resting(PAGE);
    s.present_over(2, STACKED, 0, VIEW);
    s.dismiss(100, VIEW);
    assert_eq!((s.id(), s.over_id(), s.is_open(1)), (Some(1), None, false));
    s.present_over(2, STACKED, 200, VIEW);
    s.present(4, PAGE, 200, VIEW);
    assert_eq!((s.id(), s.over_id()), (Some(4), None));
    s.present_over(2, STACKED, 200, VIEW);
    s.dismiss_over(300, VIEW);
    assert_eq!(s.over_id(), Some(2), "still on its way out");
    s.tick(s.rest_at());
    assert_eq!((s.id(), s.over_id()), (Some(4), None));
}

#[test]
fn no_sheet_draws_nothing() {
    let s: Sheets<u8> = Sheets::default();
    let ui = draw(&s, 0, false);
    assert!(ui.cmds.is_empty() && ui.gestures.is_empty() && s.rest_at() == 0);
}
