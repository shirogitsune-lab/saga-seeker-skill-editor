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
#[test]
#[ignore = "requires an interactive Windows desktop"]
fn shared_history() {
    let trace = Rc::new(RefCell::new(Vec::new()));
    let record = trace.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let opened = super::open(cx);
        cx.spawn(async move |cx| {
            let (main, editor) = opened.await.unwrap();
            let other = cx.update(|cx| super::open_other(editor.read(cx).field.clone(), cx));
            let (second, other) = other.await.unwrap();
            for (handle, key) in [
                (main, "甲"),
                (second, "乙"),
                (main, "ctrl-z"),
                (second, "ctrl-y"),
            ] {
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
                handle
                    .update(cx, |_, window, cx| {
                        let field = if handle == main {
                            editor.read(cx).field.clone()
                        } else {
                            other.read(cx).field.clone()
                        };
                        window.focus(&field.focus_handle(cx), cx);
                        if key.starts_with("ctrl") {
                            window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                        } else {
                            field.update(cx, |s, cx| {
                                s.select_all(window, cx);
                                s.replace_text_in_range(None, key, window, cx);
                            });
                        }
                        record.borrow_mut().push((
                            editor.read(cx).field.read(cx).value(),
                            other.read(cx).field.read(cx).value(),
                        ));
                    })
                    .unwrap();
            }
            for (key, expected) in [
                ("tab", (2, false)),
                ("space", (1, false)),
                ("tab", (1, false)),
                ("space", (2, false)),
                ("tab", (2, false)),
                ("space", (2, true)),
                ("tab", (2, true)),
                ("space", (2, false)),
            ] {
                cx.background_executor()
                    .timer(Duration::from_millis(130))
                    .await;
                second
                    .update(cx, |_, window, cx| {
                        let keystroke = Keystroke::parse(key).unwrap();
                        window.dispatch_keystroke(keystroke.clone(), cx);
                        window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent { keystroke }), cx);
                    })
                    .unwrap();
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                cx.update(|cx| {
                    assert_eq!(
                        other.read(cx).picture.as_ref().unwrap().read(cx).preview(),
                        expected,
                        "after {key}"
                    )
                });
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    let rows = trace.borrow();
    assert_eq!(rows.len(), 4);
    for ((main, other), expected) in rows.iter().zip(["甲", "乙", "甲", "乙"]) {
        assert_eq!(main.as_ref(), expected);
        assert_eq!(main, other);
    }
}
