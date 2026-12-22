#![forbid(unsafe_code)]
#[path = "../../../r1a/check.rs"]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "R1-A also defines a text-file picker name unused by this HTML trial"
    )
)]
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
mod save;
mod sheet;

struct Probe {
    field: Entity<TextareaState>,
    result: &'static str,
    dialog_open: bool,
    run: Option<save::Run>,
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
        .child(Textarea::new(field).aria_label("基本設定").h_32())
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
        for (i, label) in ["文字を確認", "原本を確認…", "別名で保存…"]
            .into_iter()
            .enumerate()
        {
            actions = actions.child(
                Button::new(label)
                    .label(label)
                    .disabled(i != 0 && (self.dialog_open || self.run.is_none()))
                    .on_click(cx.listener(move |this, _, window, cx| {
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
                        if this.field.read(cx).is_composing() {
                            this.result = "変換を確定または取り消してください。";
                            cx.notify();
                            return;
                        }
                        let Some(run) = this.run.as_ref() else { return };
                        let value = this.field.read(cx).value();
                        let dir = run.directory().to_owned();
                        let name = if i == 2 {
                            "edited.html"
                        } else {
                            "original.html"
                        };
                        let dialog = rfd::FileDialog::new()
                            .set_parent(window)
                            .set_title(label)
                            .set_directory(&dir)
                            .set_file_name(name)
                            .add_filter("合成シート", &["html"]);
                        this.dialog_open = true;
                        cx.notify();
                        cx.spawn(async move |view, cx| {
                            if view.upgrade().is_none() {
                                return;
                            }
                            let choice = if i == 2 {
                                dialog.save_file()
                            } else {
                                dialog.pick_file()
                            };
                            let _ = view.update(cx, |this, cx| {
                                this.dialog_open = false;
                                this.result = match (choice, this.run.as_mut()) {
                                    (None, _) => "取り消しました",
                                    (Some(path), _) if i == 1 => {
                                        trial::selected(Some(&path), &dir.join(name))
                                    }
                                    (Some(_), _)
                                        if this.field.read(cx).is_composing()
                                            || this.field.read(cx).value() != value =>
                                    {
                                        "入力が変わりました。内容を確認して再度保存してください。"
                                    }
                                    (Some(path), Some(run)) => match run.save(&path, &value) {
                                        Ok(()) => "合成シートを別名で保存しました",
                                        Err(error) => error.message(),
                                    },
                                    _ => "試験用の原本を作成できませんでした。",
                                };
                                cx.notify();
                            });
                        })
                        .detach();
                    })),
            );
        }
        panel
            .child(actions)
            .child(Label::new(self.result))
            .child(self.places(cx))
    }
}

fn open(cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<Probe>)>> {
    gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
        let run = save::Run::new().ok();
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
                result: if run.is_some() {
                    "試験用フォルダーに edited.html または edited-数字.html で保存できます。"
                } else {
                    "試験用の原本を作成できません。保存先の権限を確認してください。"
                },
                run,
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
