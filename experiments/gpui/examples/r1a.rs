#![forbid(unsafe_code)]
#[path = "../../r1a/mod.rs"]
mod trial;

use gpui_kit::{
    component::{
        button::Button,
        input::{Textarea, TextareaState},
        label::Label,
    },
    *,
};

struct Probe {
    field: Entity<TextareaState>,
    result: &'static str,
    dialog_open: bool,
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = div()
            .size_full()
            .bg(rgb(0xffffff))
            .text_color(rgb(0x151515))
            .font_family("Arial")
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .child(Label::new(trial::LABEL))
            .child(
                Textarea::new(&self.field)
                    .aria_label(trial::LABEL)
                    .tab_index(1)
                    .h(px(130.)),
            );
        for (i, label) in trial::ACTIONS.into_iter().enumerate() {
            panel = panel.child(
                Button::new(label)
                    .label(label)
                    .tab_index(i as isize + 2)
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
                    })),
            );
        }
        panel.child(Label::new(self.result))
    }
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
        gpui_kit::open_window(WindowOptions::default(), cx, |window, cx| {
            let field = cx.new(|cx| {
                TextareaState::new(window, cx)
                    .rows(4)
                    .default_value(trial::SAMPLE)
            });
            cx.new(|_| Probe {
                field,
                result: "未確認",
                dialog_open: false,
            })
        })
        .detach_and_log_err(cx);
    });
}
