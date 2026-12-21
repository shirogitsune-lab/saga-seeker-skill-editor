use gpui_kit::{EntityInputHandler, Focusable, KeyUpEvent, Keystroke, PlatformInput};
use std::{cell::RefCell, rc::Rc, time::Duration};

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn keyboard_round_trip() {
    let trace = Rc::new(RefCell::new(Vec::new()));
    let record = trace.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let opened = super::open(cx);
        cx.spawn(async move |cx| {
            let (window, view) = opened.await.unwrap();
            for key in [
                "ctrl-a",
                "delete",
                "tab",
                "space",
                "shift-tab",
                "ctrl-z",
                "ctrl-a",
                "lines",
                "ctrl-a",
                "tab",
                "shift-tab",
                "shift-tab",
                "tab",
                "ctrl-z",
                "ctrl-a",
                "mark",
                "tab",
                "shift-tab",
                "commit",
                "tab",
                "space",
                "tab",
                "tab",
                "tab",
                "filter",
                "tab",
                "space",
            ] {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                window
                    .update(cx, |_, window, cx| {
                        let field = view.read(cx).field.clone();
                        match key {
                            "filter" => view.read(cx).search.clone().update(cx, |s, cx| {
                                s.replace_text_in_range(None, "森", window, cx)
                            }),
                            "mark" => field.update(cx, |s, cx| {
                                s.replace_and_mark_text_in_range(None, "にほん", None, window, cx)
                            }),
                            "commit" | "lines" => field.update(cx, |s, cx| {
                                s.replace_text_in_range(
                                    None,
                                    if key == "lines" {
                                        "一\n  二"
                                    } else {
                                        "日本語"
                                    },
                                    window,
                                    cx,
                                )
                            }),
                            _ => {
                                let keystroke = Keystroke::parse(key).unwrap();
                                window.dispatch_keystroke(keystroke.clone(), cx);
                                window.dispatch_event(
                                    PlatformInput::KeyUp(KeyUpEvent { keystroke }),
                                    cx,
                                );
                            }
                        }
                        record.borrow_mut().push((
                            key,
                            field.read(cx).value(),
                            field.focus_handle(cx).is_focused(window),
                            view.read(cx).result,
                            view.read(cx).search.focus_handle(cx).is_focused(window),
                            view.read(cx).order.visible(""),
                        ));
                    })
                    .unwrap();
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    let rows = trace.borrow();
    for row in rows.iter() {
        eprintln!("{row:?}");
    }
    assert_eq!(rows.len(), 27);
    for (ix, expected) in [
        (1, ""),
        (2, ""),
        (4, ""),
        (5, super::trial::SAMPLE),
        (9, "一\n  二"),
        (10, "一\n  二"),
        (11, "一\n  二"),
        (12, "一\n  二"),
        (13, super::trial::SAMPLE),
        (16, "にほん"),
        (17, "にほん"),
        (19, "日本語"),
    ] {
        assert_eq!(rows[ix].1.as_ref(), expected, "step {ix}");
        assert_eq!(rows[ix].2, !matches!(ix, 2 | 9 | 11 | 19), "focus at {ix}");
    }
    assert_eq!(rows[3].3, "入力してください");
    assert_eq!(rows[20].3, "日本語のみ一致");
    assert!(rows[23].4);
    assert_eq!(rows[26].5, ["森の泉", "港町", "森の道"]);
}
