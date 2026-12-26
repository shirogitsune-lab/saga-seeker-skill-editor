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

use gpui_kit::base::StyledExt;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    component::{
        ActiveTheme, Disableable, Theme, ThemeMode, WindowExt,
        button::{Button, ButtonVariants},
        dialog::DialogEntrance,
        input::{
            IndentInline, Input, InputEvent, InputState, OutdentInline, Textarea, TextareaState,
        },
        label::Label,
    },
    *,
};

mod dialog;
#[cfg(test)]
mod keyboard;
mod order;
mod picture;
mod save;
mod sheet;

const V230_TABS: [&str; 6] = [
    "基本情報",
    "ステータス",
    "スキル",
    "性格キーワード",
    "思い出",
    "ボイス・追加アイコン",
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Appearance {
    Light,
    Dark,
    HighContrast,
}

impl Appearance {
    fn next(self) -> Self {
        match self {
            Self::Light => Self::Dark,
            Self::Dark => Self::HighContrast,
            Self::HighContrast => Self::Light,
        }
    }
    fn button_label(self) -> &'static str {
        match self {
            Self::Light => "テーマ: ライト",
            Self::Dark => "テーマ: ダーク",
            Self::HighContrast => "テーマ: ハイコントラスト",
        }
    }
}

struct Probe {
    field: Entity<TextareaState>,
    result: &'static str,
    dialog: dialog::Dialog,
    _field_events: Subscription,
    other_open: bool,
    backup_failed: bool,
    font_warning: bool,
    run: Option<save::Run>,
    search: Entity<InputState>,
    order: order::Order,
    _search_events: Subscription,
    preview_image: Option<std::sync::Arc<Image>>,
    appearance: Appearance,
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
        .child(Textarea::new(field).aria_label("基本設定").h_40())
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

struct Other {
    field: Entity<TextareaState>,
    picture: Option<Entity<picture::Picture>>,
}

impl Render for Other {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_4()
            .gap_2()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(Label::new("基本設定（元の画面と共有）"))
            .child(profile_input(&self.field))
            .child(div().flex_1().min_h_0().children(self.picture.clone()))
    }
}

fn open_other(
    field: Entity<TextareaState>,
    cx: &mut App,
) -> Task<Result<(AnyWindowHandle, Entity<Other>)>> {
    gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
        window.focus(&field.focus_handle(cx), cx);
        let guard = field.clone();
        window.on_window_should_close(cx, move |_, cx| !guard.read(cx).is_composing());
        let picture = picture::Picture::new().map(|p| cx.new(|_| p));
        cx.new(|_| Other { field, picture })
    })
}

impl Probe {
    fn finish_compare(
        &mut self,
        result: Result<(AnyWindowHandle, Entity<Other>)>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok((_, other)) => {
                cx.observe_release(&other, |this, _, cx| {
                    this.other_open = false;
                    cx.notify();
                })
                .detach();
            }
            Err(_) => {
                self.other_open = false;
                self.result = "別の画面を開けません。元の画面で編集を続けられます。";
                cx.notify();
            }
        }
    }

    fn compare(&mut self, cx: &mut Context<Self>) {
        if self.other_open || self.dialog.busy() {
            return;
        }
        if self.field.read(cx).is_composing() {
            self.result = "変換を確定または取り消してください。";
            cx.notify();
            return;
        }
        self.other_open = true;
        cx.notify();
        let task = open_other(self.field.clone(), cx);
        cx.spawn(async move |view, cx| {
            let result = task.await;
            let _ = view.update(cx, |this, cx| this.finish_compare(result, cx));
        })
        .detach();
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Inspect,
    Save,
    SaveAndClose,
}

struct PickOutcome<'a> {
    action: Pick,
    ticket: u64,
    choice: Option<std::path::PathBuf>,
    value: &'a str,
    focus: Option<FocusHandle>,
}

fn close_prompt(run_available: bool, uncertain: bool) -> &'static str {
    if !run_available {
        "保存機能を使用できません。必要な内容をコピーするには、キャンセルして編集画面に戻ってください。破棄すると、そのまま終了します。"
    } else if uncertain {
        "保存結果を確認できないため、再保存できません。必要な内容をコピーするには、キャンセルして編集画面に戻ってください。破棄すると、そのまま終了します。"
    } else {
        "基本設定を別名で保存しますか？ 破棄すると変更を保存せずに閉じます。"
    }
}

impl Probe {
    fn save_uncertain(&self) -> bool {
        self.run.as_ref().is_some_and(save::Run::is_uncertain)
    }

    fn can_start_save(&self) -> bool {
        self.run.is_some() && !self.dialog.busy() && !self.save_uncertain()
    }

    fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if window.has_active_dialog(cx) {
            return false;
        }
        let field = self.field.read(cx);
        if self.dialog.busy() || self.other_open || field.is_composing() {
            self.result = "変換を終了し、ダイアログと別窓を閉じてください。";
            cx.notify();
            return false;
        }
        let baseline = self.run.as_ref().map_or(trial::SAMPLE, save::Run::baseline);
        if field.value().as_ref() == baseline {
            return true;
        }
        let view = cx.entity().downgrade();
        let run_available = self.run.is_some();
        let uncertain = self.save_uncertain();
        let unavailable = !run_available || uncertain;
        let prompt = close_prompt(run_available, uncertain);
        window.open_dialog(cx, move |dialog, _, _| {
            let view = view.clone();
            dialog
                .entrance(DialogEntrance::None)
                .title("未保存の変更があります")
                .child(Label::new(prompt))
                .footer(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2()
                        .child(
                            Button::new("save-close")
                                .label("別名保存")
                                .disabled(unavailable)
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let _ = view.update(cx, |this, cx| {
                                        this.pick(Pick::SaveAndClose, window, cx)
                                    });
                                }),
                        )
                        .child(
                            Button::new("discard")
                                .label("破棄")
                                .on_click(|_, window, _| window.remove_window()),
                        )
                        .child(
                            Button::new("cancel-close")
                                .label("キャンセル")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
        });
        false
    }

    fn finish_save(
        &mut self,
        ticket: u64,
        choice: Option<std::path::PathBuf>,
        value: &str,
        cx: &App,
    ) -> bool {
        let current = self.dialog.finish(ticket);
        let field = self.field.read(cx);
        self.result = match (choice, self.run.as_mut()) {
            (None, _) => "取り消しました",
            (Some(_), _) if !current || field.is_composing() || field.value().as_ref() != value => {
                "入力が変わりました。内容を確認して再度保存してください。"
            }
            (Some(path), Some(run)) => match run.save(&path, value) {
                Ok(()) => {
                    self.result = "合成シートを別名で保存しました";
                    return true;
                }
                Err(error) => error.message(),
            },
            _ => "試験用の原本を作成できませんでした。",
        };
        false
    }

    fn complete_pick(
        &mut self,
        outcome: PickOutcome<'_>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if outcome.action == Pick::Inspect {
            self.dialog.finish(outcome.ticket);
            if let Some(run) = self.run.as_ref() {
                self.result = outcome.choice.as_deref().map_or("取り消しました", |path| {
                    trial::selected(Some(path), &run.directory().join("original.html"))
                });
            }
        } else if self.finish_save(outcome.ticket, outcome.choice, outcome.value, cx)
            && outcome.action == Pick::SaveAndClose
        {
            window.remove_window();
            return;
        }
        if let Some(focus) = outcome.focus {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn pick(&mut self, action: Pick, window: &mut Window, cx: &mut Context<Self>) {
        if self.field.read(cx).is_composing() {
            self.result = "変換を確定または取り消してください。";
            cx.notify();
            return;
        }
        if action != Pick::Inspect && self.save_uncertain() {
            self.result = save::Failure::Unconfirmed.message();
            cx.notify();
            return;
        }
        let Some(run) = self.run.as_ref() else { return };
        let Some(ticket) = self.dialog.begin() else {
            return;
        };
        let value = self.field.read(cx).value();
        let dir = run.directory().to_owned();
        let (label, name) = match action {
            Pick::Inspect => ("原本を確認…", "original.html"),
            Pick::Save | Pick::SaveAndClose => ("別名で保存…", "edited.html"),
        };
        let dialog = rfd::FileDialog::new()
            .set_parent(window)
            .set_title(label)
            .set_directory(&dir)
            .set_file_name(name)
            .add_filter("合成シート", &["html"]);
        let owner = window.window_handle();
        let focus = window.focused(cx);
        cx.notify();
        // Release the App borrow before the native modal loop dispatches cursor timers.
        cx.spawn(async move |view, cx| {
            if view.upgrade().is_none() {
                return;
            }
            let choice = if action == Pick::Inspect {
                dialog.pick_file()
            } else {
                dialog.save_file()
            };
            let _ = owner.update(cx, |_, window, cx| {
                let _ = view.update(cx, |this, cx| {
                    this.complete_pick(
                        PickOutcome {
                            action,
                            ticket,
                            choice,
                            value: &value,
                            focus,
                        },
                        window,
                        cx,
                    );
                });
            });
        })
        .detach();
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dirty = {
            let baseline = self.run.as_ref().map_or(trial::SAMPLE, save::Run::baseline);
            self.field.read(cx).value().as_ref() != baseline
        };
        let status_badge = if self.run.is_none() {
            "● 保存不可（初期化失敗）"
        } else if self.save_uncertain() {
            "● 保存結果不明（再保存不可）"
        } else if dirty {
            "● 未保存の変更あり"
        } else {
            "● 正常（変更なし）"
        };
        let hc = self.appearance == Appearance::HighContrast;
        // Inherit v2.3.0 semantic palette tokens (theme_manager.py) for Light / Dark / HighContrast.
        let (canvas_bg, panel_bg, card_bg, inner_bg, border_col, accent_col, muted_col, status_col) =
            match self.appearance {
                Appearance::Light => (
                    rgb(0xeaf1f8),
                    rgb(0xf6faff),
                    rgb(0xffffff),
                    rgb(0xf8fbfd),
                    rgb(0x6f7d88),
                    rgb(0x006f89),
                    rgb(0x4d5a66),
                    if self.run.is_none() || self.save_uncertain() {
                        rgb(0xa32135)
                    } else if dirty {
                        rgb(0x835600)
                    } else {
                        rgb(0x176b3a)
                    },
                ),
                Appearance::Dark => (
                    rgb(0x111725),
                    rgb(0x1b2634),
                    rgb(0x233142),
                    rgb(0x1a2533),
                    rgb(0x6e7d8b),
                    rgb(0x2697b1),
                    rgb(0xb0bec5),
                    if self.run.is_none() || self.save_uncertain() {
                        rgb(0xff7b89)
                    } else if dirty {
                        rgb(0xf5c156)
                    } else {
                        rgb(0x82d19d)
                    },
                ),
                Appearance::HighContrast => (
                    rgb(0x030303),
                    rgb(0x0c0c0c),
                    rgb(0x000000),
                    rgb(0x000000),
                    rgb(0xffffff),
                    rgb(0x00d7ff),
                    rgb(0xe0e0e0),
                    if self.run.is_none() || self.save_uncertain() {
                        rgb(0xff5c77)
                    } else if dirty {
                        rgb(0xffea00)
                    } else {
                        rgb(0x67ff91)
                    },
                ),
            };

        // Top summary & file-operations bar (v2.3.0 hierarchy; Theme toggle moved here to avoid Save As mis-clicks)
        let top_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded_lg()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(border_col)
            .bg(panel_bg)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_lg()
                            .font_bold()
                            .child(Label::new("合成キャラクター（R1-B 代表画面試作）")),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted_col)
                            .child(Label::new(
                                "合成シート（基本設定1項目のみ保存対象） | スキル枠: 1/6（読み取り専用） | 性格キーワード: 0/6 件",
                            )),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(Button::new("open-html").label("HTMLファイルを開く").disabled(true))
                    .child(Button::new("new-sheet").label("新規作成").disabled(true))
                    .child(Button::new("import-md").label("Markdownから新規作成").disabled(true))
                    .child(Button::new("export-md").label("Markdownを書き出す").disabled(true))
                    .child(
                        Button::new("theme")
                            .label(self.appearance.button_label())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.appearance = this.appearance.next();
                                let mode = match this.appearance {
                                    Appearance::Light => ThemeMode::Light,
                                    Appearance::Dark | Appearance::HighContrast => ThemeMode::Dark,
                                };
                                Theme::change(mode, Some(window), cx);
                                cx.refresh_windows();
                                cx.notify();
                            })),
                    ),
            );

        // 6-tab bar in exact v2.3.0 order (only 基本情報 is active)
        let mut tabs = div().flex().flex_wrap().gap_2();
        for (idx, tab_name) in V230_TABS.into_iter().enumerate() {
            if idx == 0 {
                tabs = tabs.child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .border_2()
                        .border_color(accent_col)
                        .bg(card_bg)
                        .font_bold()
                        .child(Label::new(tab_name)),
                );
            } else {
                tabs = tabs.child(Button::new(tab_name).label(tab_name).disabled(true));
            }
        }

        // Left column: read-only character name + profile comparison + separate auxiliary trial card
        let name_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_xl()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(border_col)
            .bg(card_bg)
            .child(div().font_bold().child(Label::new("キャラクター")))
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_sm()
                    .border_1()
                    .border_color(border_col)
                    .bg(inner_bg)
                    .child(Label::new(
                        "名前（読み取り専用・試作対象外）: 合成キャラクター",
                    )),
            );

        let profile_card = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_xl()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(border_col)
            .bg(card_bg)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .font_bold()
                            .child(Label::new("プロフィール比較（基本設定のみ編集・保存可能）")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_3()
                    .child(
                        div()
                            .flex_grow(2.0)
                            .min_w(px(280.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(div().font_bold().child(Label::new("基本設定（編集対象）")))
                            .child(profile_input(&self.field))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(Button::new("文字を確認").label("文字を確認").on_click(
                                        cx.listener(|this, _, _, cx| {
                                            if this.dialog.busy() {
                                                return;
                                            }
                                            this.result =
                                                trial::check(&this.field.read(cx).value());
                                            cx.notify();
                                        }),
                                    ))
                                    .child(
                                        Button::new("other")
                                            .label("別窓で編集・画像を試す…")
                                            .disabled(self.other_open || self.dialog.busy())
                                            .on_click(
                                                cx.listener(|this, _, _, cx| this.compare(cx)),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(border_col)
                            .bg(inner_bg)
                            .child(div().font_bold().child(Label::new("右側の項目: 性格")))
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted_col)
                                    .child(Label::new("（読み取り専用・R1-B対象外）")),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .flex()
                            .flex_col()
                            .gap_1()
                            .p_2()
                            .rounded_md()
                            .border_1()
                            .border_color(border_col)
                            .bg(inner_bg)
                            .child(
                                div()
                                    .font_bold()
                                    .child(Label::new("選択中の性格キーワード")),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted_col)
                                    .child(Label::new("（参照表示・未選択 0/6）")),
                            ),
                    ),
            );

        // Separate auxiliary card so trial search/reorder does not crowd the profile comparison editor
        let aux_card = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_xl()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(border_col)
            .bg(panel_bg)
            .child(self.places(cx));

        // Right column: character image card (synthetic preview only; replacement disabled)
        let mut image_card = div()
            .w(px(240.))
            .min_w(px(200.))
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_xl()
            .when(hc, |d| d.border_2())
            .when(!hc, |d| d.border_1())
            .border_color(border_col)
            .bg(card_bg)
            .child(div().font_bold().child(Label::new("キャラクター画像")));
        if let Some(image) = self.preview_image.clone() {
            image_card = image_card.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(border_col)
                    .bg(inner_bg)
                    .child(img(image).w(px(144.)).h(px(96.))),
            );
        }
        image_card = image_card
            .child(
                div()
                    .text_sm()
                    .text_color(muted_col)
                    .child(Label::new("合成画像（読み取り専用・保存対象外）")),
            )
            .child(
                Button::new("replace-img")
                    .label("画像を差し替える")
                    .disabled(true),
            )
            .child(
                Button::new("reload-img")
                    .label("プレビューを再読込")
                    .disabled(true),
            );

        let main_body = div()
            .id("form")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .p_3()
            .gap_3()
            .child(top_bar)
            .child(tabs)
            .when(self.font_warning, |panel| {
                panel.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .border_2()
                        .border_color(border_col)
                        .child(Label::new(
                            "[警告] Check Japanese fonts in Windows. 日本語の表示を確認してください。",
                        )),
                )
            })
            .when(self.backup_failed, |panel| {
                panel.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .border_2()
                        .border_color(border_col)
                        .child(Label::new(
                            "[警告] 入力の控えを残せません。画面を閉じる前に本文をコピーし、空き容量と入力の長さを確認してください。",
                        )),
                )
            })
            .when(self.save_uncertain(), |panel| {
                panel.child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_sm()
                        .border_2()
                        .border_color(border_col)
                        .child(Label::new(
                            "[警告] 保存先が更新された可能性があります。保存先の内容を確認してください。この実行中は再保存できません。必要な編集内容は閉じる前にコピーしてください。",
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(300.))
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(name_card)
                            .child(profile_card)
                            .child(aux_card),
                    )
                    .child(image_card),
            );

        // Fixed bottom status bar with prominent Save As CTA on the far right (v2.3.0 layout)
        let status_bar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(border_col)
            .bg(panel_bg)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .font_bold()
                            .text_color(status_col)
                            .child(Label::new(status_badge)),
                    )
                    .child(Label::new(self.result)),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("原本を確認…")
                            .label("原本を確認…")
                            .disabled(self.dialog.busy() || self.run.is_none())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.dialog.busy() {
                                    return;
                                }
                                this.pick(Pick::Inspect, window, cx);
                            })),
                    )
                    .child(
                        Button::new("別名で保存…")
                            .label("別名で保存…")
                            .primary()
                            .disabled(!self.can_start_save())
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.dialog.busy() {
                                    return;
                                }
                                this.pick(Pick::Save, window, cx);
                            })),
                    ),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(canvas_bg)
            .text_color(cx.theme().foreground)
            .child(main_body)
            .child(status_bar)
    }
}

fn open(cx: &mut App) -> Task<Result<(AnyWindowHandle, Entity<Probe>)>> {
    gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
        let (run, result) = match save::Run::new() {
            Ok(run) => (
                Some(run),
                "試験用フォルダーに edited.html または edited-数字.html で保存できます。",
            ),
            Err(error) => (None, save::setup_message(error.kind())),
        };
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(4)
                .default_value(trial::SAMPLE)
        });
        window.focus(&field.focus_handle(cx), cx);
        let search = cx.new(|cx| InputState::new(window, cx));
        let view = cx.new(|cx| {
            let events = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify()
                }
            });
            let field_events =
                cx.subscribe(&field, |this: &mut Probe, _, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.dialog.changed();
                        let field = this.field.read(cx);
                        if !field.is_composing() {
                            this.backup_failed = this
                                .run
                                .as_mut()
                                .is_none_or(|run| run.checkpoint(&field.value()).is_err());
                        }
                        cx.notify();
                    }
                });
            Probe {
                field,
                result,
                run,
                dialog: dialog::Dialog::default(),
                _field_events: field_events,
                other_open: false,
                backup_failed: false,
                font_warning: !has_japanese_font(&cx.text_system().all_font_names()),
                search,
                order: order::Order::default(),
                _search_events: events,
                preview_image: picture::Picture::sample_image(),
                appearance: Appearance::Light,
            }
        });
        let owner = view.downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            owner
                .update(cx, |this, cx| this.request_close(window, cx))
                .unwrap_or(true)
        });
        view
    })
}

fn has_japanese_font(names: &[String]) -> bool {
    names.iter().any(|name| {
        matches!(
            name.as_str(),
            "Yu Gothic UI"
                | "Yu Gothic"
                | "Meiryo"
                | "Meiryo UI"
                | "MS Gothic"
                | "游ゴシック"
                | "メイリオ"
                | "Noto Sans CJK JP"
                | "Noto Sans JP"
        )
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Startup {
    Graphics,
    Window,
}
impl Startup {
    fn message(self) -> &'static str {
        match self {
            Self::Graphics => {
                "描画を開始できませんでした。再起動しても続く場合はグラフィックスの動作環境を確認してください。"
            }
            Self::Window => {
                "編集画面を開けませんでした。他のアプリを閉じてから、もう一度起動してください。"
            }
        }
    }
}
fn launch(#[cfg(test)] simulate: Option<Startup>) -> Option<Startup> {
    let failure = std::rc::Rc::new(std::cell::Cell::new(Some(Startup::Graphics)));
    let report = failure.clone();
    gpui_kit::application()
        .with_windowing(WindowingRequest::Headless)
        .run(move |cx| {
            let init =
                cx.request_windowing(WindowingRequest::Windowed(GraphicalEnvironment::detect()));
            cx.spawn(async move |cx| {
                let connected = init.await.is_ok();
                #[cfg(test)]
                let connected = connected && simulate != Some(Startup::Graphics);
                if !connected {
                    cx.update(|cx| cx.quit());
                    return;
                }
                report.set(Some(Startup::Window));
                #[cfg(test)]
                if simulate == Some(Startup::Window) {
                    cx.update(|cx| cx.quit());
                    return;
                }
                let opening = cx.update(|cx| {
                    gpui_kit::init(cx);
                    cx.on_window_closed(|cx, _| {
                        if cx.windows().is_empty() {
                            cx.quit();
                        }
                    })
                    .detach();
                    open(cx)
                });
                if opening.await.is_err() {
                    cx.update(|cx| cx.quit());
                    return;
                }
                report.set(None);
            })
            .detach();
        });
    failure.get()
}
fn main() -> std::process::ExitCode {
    if let Some(error) = launch(
        #[cfg(test)]
        None,
    ) {
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("R1-B 起動エラー")
            .set_description(error.message())
            .show();
        std::process::ExitCode::FAILURE
    } else {
        std::process::ExitCode::SUCCESS
    }
}
