#![forbid(unsafe_code)]

use gpui_kit::{component::label::Label, *};

struct Probe;

impl Render for Probe {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().child(Label::new("Saga & Seeker R0"))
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
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Probe))
            .detach_and_log_err(cx);
    });
}
