# rustcanvas-sheet

Bottom sheets for [rustcanvas](https://github.com/trmquang93/rustcanvas) apps: detents, a spring, drag to dismiss, and a second
sheet stacked or floating over the first. It is plain Rust drawing over `Ui<A>`, so it needs no native code on iOS or Android.

## Install

```toml
[dependencies]
rustcanvas = "0.2"
rustcanvas-sheet = "0.1"
```

## Use

Keep a `Sheets<Id>` in the app state, where `Id` is your own type that names a sheet.

```rust
use rustcanvas::{Cx, GestureEvent, Rect, Ui};
use rustcanvas_sheet::{Detent, SheetActions, SheetOutcome, SheetStyle, Sheets, Surface};

#[derive(Clone, Copy, PartialEq)]
enum Id {
    Filters,
}

#[derive(Clone, PartialEq)]
enum Action {
    Open,
    CloseSheet,
    CloseOver,
    Nothing,
}

struct State {
    sheets: Sheets<Id>,
    /// `ui.viewport` of the last frame.
    view: Rect,
}

const FILTERS: SheetStyle = SheetStyle { detents: &[Detent::Medium, Detent::Large], surface: Surface::GROUPED };

// in `App::update`
fn update(state: &mut State, action: Action, cx: &mut Cx) {
    match action {
        Action::Open => state.sheets.present(Id::Filters, FILTERS, cx.now, state.view),
        Action::CloseSheet => state.sheets.dismiss(cx.now, state.view),
        Action::CloseOver => state.sheets.dismiss_over(cx.now, state.view),
        Action::Nothing => {}
    }
    // a sheet moves only while the host draws
    cx.animate(state.sheets.rest_at().saturating_sub(cx.now) as f32);
}

// at the end of `App::view`
fn view(state: &State, ui: &mut Ui<Action>) {
    let act = SheetActions { dim: Action::CloseSheet, keep: Action::Nothing, over_dim: Action::CloseOver, dim_label: "Close" };
    state.sheets.draw(ui, act, |ui, id, area| match id {
        Id::Filters => ui.fill(area.inset(16.0), 12.0, 0xFF007AFF),
    });
}

// in `App::on_gesture`
fn on_gesture(state: &mut State, id: &str, event: GestureEvent, cx: &mut Cx) -> bool {
    match state.sheets.gesture(id, event, cx, state.view) {
        SheetOutcome::Ignored => false,
        SheetOutcome::Moved => true,
        SheetOutcome::Dismissed(_) => true,
    }
}

// in `App::tick`
fn tick(state: &mut State, now: u64) {
    state.sheets.tick(now);
}
```

## Detents

| Detent | Rests at | Use |
|-|-|-|
| `Medium` | 47% of the screen height | lower sheet |
| `Large` | 56 pt, or the top inset | lower sheet |
| `Page` | 59 pt, edge to edge, no drag indicator | lower sheet |
| `Stacked` | 10 pt under a page sheet, which shrinks behind it | upper sheet (`present_over`) |
| `Floating` | 48% of the screen height, 8 pt margins | upper sheet (`present_over`) |

`SheetStyle.surface` is `Surface::GROUPED`, `PLAIN`, `GLASS`, or your own colours. Distances are iOS points.

## Development

```sh
cargo test && cargo fmt --check && cargo clippy --all-targets -- -D warnings
```

## License

MIT OR Apache-2.0.
