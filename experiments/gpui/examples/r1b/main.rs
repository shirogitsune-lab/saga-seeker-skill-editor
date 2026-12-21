#![forbid(unsafe_code)]
#[path = "../../../r1a/mod.rs"]
mod trial;

use gpui_kit::{
    component::{
        ActiveTheme, Disableable,
        button::Button,
        input::{
            IndentInline, Input, InputEvent, InputState, OutdentInline, Textarea, TextareaState,
        },
        label::Label,
    },
    *,
};

#[cfg(test)]
mod keyboard;
mod order;

struct Probe {
    field: Entity<TextareaState>,
    result: &'static str,
    dialog_open: bool,
    search: Entity<InputState>,
    order: order::Order,
    _search_events: Subscription,
}

fn profile_input(field: &Entity<TextareaState>) -> impl IntoElement {
    let next = field.clone();
    let previous = field.clone();
    // Intercept only the textarea's indent actions. Windows IME gets first
    // refusal at the platform layer. Never traverse while marked text remains.
    div()
        .capture_action(move |_: &IndentInline, window, cx| {
            cx.stop_propagation();
            if !next.read(cx).is_composing() {
                window.focus_next(cx);
            }
        })
        .capture_action(move |_: &OutdentInline, window, cx| {
            cx.stop_propagation();
            if !previous.read(cx).is_composing() {
                window.focus_prev(cx);
            }
        })
        .child(Textarea::new(field).aria_label(trial::LABEL).h_32())
}

struct DragPlace(&'static str);
impl Render for DragPlace {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Label::new(self.0)
    }
}

impl Probe {
    fn places(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let names = self.order.visible(&self.search.read(cx).value());
        let mut list = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(Label::new("場所を検索（表示順の試験用）"))
            .child(Input::new(&self.search).aria_label("場所を検索"));
        if names.is_empty() {
            list = list.child(Label::new(
                "一致する場所がありません。検索語を変えてください。",
            ));
        }
        for (ix, &name) in names.iter().enumerate() {
            let mut row = div()
                .id(name)
                .flex()
                .items_center()
                .gap_2()
                .on_drop(cx.listener(move |this, from: &&'static str, _, cx| {
                    this.order
                        .move_to(&this.search.read(cx).value(), from, name);
                    cx.notify();
                }))
                .child(
                    div()
                        .id((ElementId::from(name), "drag"))
                        .flex_1()
                        .child(Label::new(name))
                        .on_drag(name, |name, _, _, cx| cx.new(|_| DragPlace(name))),
                );
            for (direction, label, neighbor) in [
                ("up", "上へ", ix.checked_sub(1)),
                ("down", "下へ", Some(ix + 1)),
            ] {
                let target = neighbor.and_then(|j| names.get(j).copied());
                row = row.child(
                    Button::new((ElementId::from(name), direction))
                        .label(label)
                        .disabled(target.is_none())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(to) = target {
                                this.order.move_to(&this.search.read(cx).value(), name, to);
                                cx.notify();
                            }
                        })),
                );
            }
            list = list.child(row);
        }
        list
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = div()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .child(Label::new("基本情報　基本設定（合成シート）"))
            .child(profile_input(&self.field));
        let mut actions = div().flex().flex_wrap().gap_2();
        for (i, label) in trial::ACTIONS.into_iter().enumerate() {
            actions = actions.child(Button::new(label).label(label).on_click(cx.listener(
                move |this, _, window, cx| {
                    if this.dialog_open {
                        return;
                    }
                    if i == 0 {
                        this.result = trial::check(&this.field.read(cx).value());
                        cx.notify();
                        return;
                    }

                    // The native modal loop dispatches cursor timers. Let the input
                    // callback release its App borrow before entering that loop.
                    let dialog = rfd::FileDialog::new().set_parent(window);
                    this.dialog_open = true;
                    cx.spawn(async move |view, cx| {
                        if view.upgrade().is_none() {
                            return;
                        }
                        let result = trial::choose(dialog, i == 2);
                        let _ = view.update(cx, |this, cx| {
                            this.dialog_open = false;
                            this.result = result;
                            cx.notify();
                        });
                    })
                    .detach();
                },
            )));
        }
        panel
            .child(actions)
            .child(Label::new(self.result))
            .child(self.places(cx))
    }
}

fn open(cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<Probe>)>> {
    gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(4)
                .default_value(trial::SAMPLE)
        });
        window.focus(&field.focus_handle(cx), cx);
        let search = cx.new(|cx| InputState::new(window, cx));
        cx.new(|cx| {
            let events = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify()
                }
            });
            Probe {
                field,
                result: "未確認",
                dialog_open: false,
                search,
                order: order::Order::default(),
                _search_events: events,
            }
        })
    })
}

fn main() {
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        open(cx).detach_and_log_err(cx);
    });
}
