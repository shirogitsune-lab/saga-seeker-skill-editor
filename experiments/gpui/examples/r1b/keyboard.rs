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
                // Hold the main window's save selection across an actual edit
                // in the other window, without driving an OS picker in this test.
                let pending = (key == "乙").then(|| {
                    editor.update(cx, |this, cx| {
                        (this.dialog.begin().unwrap(), this.field.read(cx).value())
                    })
                });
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
                if let Some((ticket, value)) = pending {
                    editor.update(cx, |this, cx| {
                        let dest = this.run.as_ref().unwrap().destination();
                        assert_eq!(value.as_ref(), "甲");
                        assert_eq!(this.field.read(cx).value().as_ref(), "乙");
                        assert!(!this.finish_save(ticket, Some(dest.clone()), &value, cx));
                        assert!(!dest.exists());
                        assert_eq!(this.run.as_ref().unwrap().baseline(), super::trial::SAMPLE);
                    });
                }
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
use super::{Startup, has_japanese_font, launch};
#[test]
fn missing_font_warns_without_changing_the_system() {
    assert!(!has_japanese_font(&["Arial".into()]));
    assert!(has_japanese_font(&["Meiryo".into()]));
}
#[test]
#[ignore = "interactive diagnostic, run separately"]
fn graphics_failure() {
    let cause = launch(Some(Startup::Graphics)).unwrap();
    assert_eq!(cause, Startup::Graphics);
    assert!(cause.message().contains("描画"));
}
#[test]
#[ignore = "interactive diagnostic, run separately"]
fn window_failure() {
    let cause = launch(Some(Startup::Window)).unwrap();
    assert_eq!(cause, Startup::Window);
    assert!(cause.message().contains("編集画面"));
}
// Only the launcher invokes this diagnostic. Model the terminal error at
// gpui_platform_windows::handle_device_lost without touching the display driver.
#[test]
#[ignore = "terminates the isolated test process; use trial.ps1 -DeviceLoss"]
fn terminal_device_loss() {
    assert_eq!(std::env::var("R1B_DISPOSABLE").as_deref(), Ok("1"));
    gpui_kit::application().run(|cx| {
        gpui_kit::init(cx);
        let opened = super::open(cx);
        cx.spawn(async move |cx| {
            let (main, editor) = opened.await.unwrap();
            for text in ["最初", "未保存🙂", "みかくてい"] {
                cx.background_executor()
                    .timer(Duration::from_millis(180))
                    .await;
                main.update(cx, |_, window, cx| {
                    let field = editor.read(cx).field.clone();
                    field.update(cx, |s, cx| {
                        s.select_all(window, cx);
                        if text == "みかくてい" {
                            s.replace_and_mark_text_in_range(None, text, None, window, cx);
                        } else {
                            s.replace_text_in_range(None, text, window, cx);
                        }
                    });
                })
                .unwrap();
            }
            cx.background_executor()
                .timer(Duration::from_millis(180))
                .await;
            eprintln!("Device lost: simulated renderer recovery failure");
            std::process::exit(73);
        })
        .detach();
    });
    panic!("diagnostic exited before injection");
}

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn unsaved_close() {
    use gpui_kit::component::WindowExt;
    let done = Rc::new(std::cell::Cell::new(false));
    let passed = done.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let opened = super::open(cx);
        cx.spawn(async move |cx| {
            let (main, editor) = opened.await.unwrap();
            let field = cx.update(|cx| editor.read(cx).field.clone());
            let mut pending = None;
            for step in 0..=8 {
                cx.background_executor()
                    .timer(Duration::from_millis(350))
                    .await;
                main.update(cx, |_, window, cx| {
                    let request = |window: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
                        editor.update(cx, |this, cx| this.request_close(window, cx))
                    };
                    match step {
                        0 => {
                            assert!(request(window, cx));
                            field.update(cx, |s, cx| {
                                s.select_all(window, cx);
                                s.replace_text_in_range(None, "変更🙂", window, cx);
                            });
                        }
                        1 => {
                            assert!(!request(window, cx));
                            assert!(!request(window, cx));
                            assert!(window.has_active_dialog(cx));
                        }
                        2 => {
                            window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
                        }
                        3 => {
                            assert!(!window.has_active_dialog(cx));
                            assert!(field.focus_handle(cx).is_focused(window));
                            editor.update(cx, |this, cx| {
                                let value = field.read(cx).value();
                                assert_eq!(value.as_ref(), "変更🙂");
                                for choice in [
                                    None,
                                    Some(
                                        this.run
                                            .as_ref()
                                            .unwrap()
                                            .directory()
                                            .join("original.html"),
                                    ),
                                ] {
                                    let id = this.dialog.begin().unwrap();
                                    assert!(!this.request_close(window, cx));
                                    assert!(!this.finish_save(id, choice, &value, cx));
                                    assert_eq!(field.read(cx).value(), value);
                                    assert_eq!(
                                        this.run.as_ref().unwrap().baseline(),
                                        super::trial::SAMPLE
                                    );
                                }
                                pending = this.dialog.begin();
                            });
                            window.dispatch_keystroke(Keystroke::parse("ctrl-z").unwrap(), cx);
                        }
                        4 => {
                            assert_eq!(field.read(cx).value().as_ref(), super::trial::SAMPLE);
                            editor.update(cx, |this, cx| {
                                let dest = this.run.as_ref().unwrap().destination();
                                assert!(!this.finish_save(
                                    pending.take().unwrap(),
                                    Some(dest.clone()),
                                    "変更🙂",
                                    cx
                                ));
                                assert!(!dest.exists());
                            });
                            assert!(request(window, cx));
                            window.dispatch_keystroke(Keystroke::parse("ctrl-y").unwrap(), cx);
                        }
                        5 => {
                            assert_eq!(field.read(cx).value().as_ref(), "変更🙂");
                            editor.update(cx, |this, cx| {
                                let dest = this.run.as_ref().unwrap().destination();
                                let id = this.dialog.begin().unwrap();
                                assert!(this.finish_save(id, Some(dest), "変更🙂", cx));
                            });
                            assert!(request(window, cx));
                            window.dispatch_keystroke(Keystroke::parse("ctrl-z").unwrap(), cx);
                        }
                        6 => {
                            assert!(!request(window, cx));
                            assert!(window.has_active_dialog(cx));
                            window.close_dialog(cx);
                        }
                        7 => {
                            window.dispatch_keystroke(Keystroke::parse("ctrl-y").unwrap(), cx);
                        }
                        _ => {
                            assert!(request(window, cx));
                            assert_eq!(field.read(cx).value().as_ref(), "変更🙂");
                            passed.set(true);
                        }
                    }
                })
                .unwrap();
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(done.get());
}
