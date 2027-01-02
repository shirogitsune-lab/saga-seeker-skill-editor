use gpui_kit::{EntityInputHandler, Focusable, KeyUpEvent, Keystroke, PlatformInput};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

async fn wait_until(
    cx: &mut gpui_kit::AsyncApp,
    timeout: Duration,
    label: &str,
    mut check: impl FnMut(&mut gpui_kit::AsyncApp) -> Result<(), String>,
) {
    let deadline = Instant::now() + timeout;
    loop {
        match check(cx) {
            Ok(()) => return,
            Err(actual) => {
                if Instant::now() >= deadline {
                    panic!("timed out waiting for {label}: {actual}");
                }
                cx.background_executor()
                    .timer(Duration::from_millis(20))
                    .await;
            }
        }
    }
}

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
    assert_eq!(rows.len(), 26);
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
    assert!(rows[22].4);
    assert_eq!(rows[25].5, ["森の泉", "港町", "森の道"]);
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
use super::{Appearance, Startup, V230_TABS, close_prompt, has_japanese_font, launch};
#[test]
fn missing_font_warns_without_changing_the_system() {
    assert!(!has_japanese_font(&["Arial".into()]));
    assert!(has_japanese_font(&["Meiryo".into()]));
}
#[test]
fn v230_basic_screen_keeps_tab_order_and_theme_cycle() {
    assert_eq!(
        V230_TABS,
        [
            "基本情報",
            "ステータス",
            "スキル",
            "性格キーワード",
            "思い出",
            "ボイス・追加アイコン",
        ]
    );
    assert_eq!(Appearance::Light.next(), Appearance::Dark);
    assert_eq!(Appearance::Dark.next(), Appearance::HighContrast);
    assert_eq!(Appearance::HighContrast.next(), Appearance::Light);
}
#[test]
fn close_prompt_matches_save_availability() {
    let normal = close_prompt(true, false);
    assert!(normal.contains("別名で保存しますか"));
    let uncertain = close_prompt(true, true);
    assert!(uncertain.contains("再保存できません"));
    assert!(uncertain.contains("キャンセル"));
    assert!(uncertain.contains("破棄"));
    let unavailable = close_prompt(false, false);
    assert!(unavailable.contains("保存機能を使用できません"));
    assert!(unavailable.contains("キャンセル"));
    assert!(unavailable.contains("破棄"));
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
    use super::{Pick, PickOutcome};
    use gpui_kit::component::WindowExt;
    let done = Rc::new(std::cell::Cell::new(false));
    let passed = done.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let opened = super::open(cx);
        cx.spawn(async move |cx| {
            let (main, editor) = opened.await.unwrap();
            let field = cx.update(|cx| editor.read(cx).field.clone());
            let timeout = Duration::from_secs(3);

            // Step 0: clean close allowed, then edit text.
            main.update(cx, |_, window, cx| {
                assert!(editor.update(cx, |this, cx| this.request_close(window, cx)));
                field.update(cx, |s, cx| {
                    s.select_all(window, cx);
                    s.replace_text_in_range(None, "変更🙂", window, cx);
                });
            })
            .unwrap();
            wait_until(cx, timeout, "edited text", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == "変更🙂" {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;

            // Step 1: unsaved close opens confirmation dialog and blocks reentrancy.
            main.update(cx, |_, window, cx| {
                assert!(!editor.update(cx, |this, cx| this.request_close(window, cx)));
                assert!(!editor.update(cx, |this, cx| this.request_close(window, cx)));
                assert!(window.has_active_dialog(cx));
            })
            .unwrap();

            // Step 2: Escape cancels dialog and restores focus to field.
            main.update(cx, |_, window, cx| {
                window.dispatch_keystroke(Keystroke::parse("escape").unwrap(), cx);
            })
            .unwrap();
            wait_until(cx, timeout, "dialog closed and field focused", |cx| {
                main.update(cx, |_, window, cx| {
                    let active = window.has_active_dialog(cx);
                    let focused = field.focus_handle(cx).is_focused(window);
                    if !active && focused {
                        Ok(())
                    } else {
                        Err(format!("active_dialog={active}, focused={focused}"))
                    }
                })
                .unwrap()
            })
            .await;

            // Step 3: SaveAndClose cancel & failure keep window open, text & baseline intact.
            let mut pending = None;
            main.update(cx, |_, window, cx| {
                let focus = Some(field.focus_handle(cx));
                editor.update(cx, |this, cx| {
                    let value = field.read(cx).value();
                    assert_eq!(value.as_ref(), "変更🙂");
                    for choice in [
                        None,
                        Some(this.run.as_ref().unwrap().directory().join("original.html")),
                    ] {
                        let id = this.dialog.begin().unwrap();
                        assert!(!this.request_close(window, cx));
                        this.complete_pick(
                            PickOutcome {
                                action: Pick::SaveAndClose,
                                ticket: id,
                                choice,
                                value: &value,
                                focus: focus.clone(),
                            },
                            window,
                            cx,
                        );
                        assert_eq!(field.read(cx).value(), value);
                        assert_eq!(this.run.as_ref().unwrap().baseline(), super::trial::SAMPLE);
                    }
                    pending = this.dialog.begin();
                });
                assert_eq!(cx.windows().len(), 1);
                window.dispatch_keystroke(Keystroke::parse("ctrl-z").unwrap(), cx);
            })
            .unwrap();
            wait_until(cx, timeout, "undo to initial sample", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == super::trial::SAMPLE {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;

            // Step 4: stale SaveAndClose after edit is rejected and keeps window open.
            main.update(cx, |_, window, cx| {
                let focus = Some(field.focus_handle(cx));
                editor.update(cx, |this, cx| {
                    let dest = this.run.as_ref().unwrap().destination();
                    this.complete_pick(
                        PickOutcome {
                            action: Pick::SaveAndClose,
                            ticket: pending.take().unwrap(),
                            choice: Some(dest.clone()),
                            value: "変更🙂",
                            focus,
                        },
                        window,
                        cx,
                    );
                    assert!(!dest.exists());
                });
                assert_eq!(cx.windows().len(), 1);
                assert!(editor.update(cx, |this, cx| this.request_close(window, cx)));
                window.dispatch_keystroke(Keystroke::parse("ctrl-y").unwrap(), cx);
            })
            .unwrap();
            wait_until(cx, timeout, "redo to edited text", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == "変更🙂" {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;

            // Step 5: normal Pick::Save succeeds and keeps window open.
            main.update(cx, |_, window, cx| {
                let focus = Some(field.focus_handle(cx));
                editor.update(cx, |this, cx| {
                    let dest = this.run.as_ref().unwrap().destination();
                    let id = this.dialog.begin().unwrap();
                    this.complete_pick(
                        PickOutcome {
                            action: Pick::Save,
                            ticket: id,
                            choice: Some(dest),
                            value: "変更🙂",
                            focus,
                        },
                        window,
                        cx,
                    );
                });
                assert_eq!(cx.windows().len(), 1);
                assert!(editor.update(cx, |this, cx| this.request_close(window, cx)));
                window.dispatch_keystroke(Keystroke::parse("ctrl-z").unwrap(), cx);
            })
            .unwrap();
            wait_until(cx, timeout, "undo away from saved baseline", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == super::trial::SAMPLE {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;

            // Step 6: unsaved close dialog opens again, then close_dialog cancels it.
            main.update(cx, |_, window, cx| {
                assert!(!editor.update(cx, |this, cx| this.request_close(window, cx)));
                assert!(window.has_active_dialog(cx));
                window.close_dialog(cx);
                window.dispatch_keystroke(Keystroke::parse("ctrl-y").unwrap(), cx);
            })
            .unwrap();
            wait_until(cx, timeout, "redo back to saved baseline", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == "変更🙂" {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;

            // Step 7: edit again and verify Pick::SaveAndClose actually closes the window.
            main.update(cx, |_, window, cx| {
                assert!(editor.update(cx, |this, cx| this.request_close(window, cx)));
                field.update(cx, |s, cx| {
                    s.select_all(window, cx);
                    s.replace_text_in_range(None, "終了時保存", window, cx);
                });
            })
            .unwrap();
            wait_until(cx, timeout, "text updated before SaveAndClose", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == "終了時保存" {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;
            main.update(cx, |_, window, cx| {
                let focus = Some(field.focus_handle(cx));
                editor.update(cx, |this, cx| {
                    let dest = this.run.as_ref().unwrap().destination();
                    let id = this.dialog.begin().unwrap();
                    this.complete_pick(
                        PickOutcome {
                            action: Pick::SaveAndClose,
                            ticket: id,
                            choice: Some(dest.clone()),
                            value: "終了時保存",
                            focus,
                        },
                        window,
                        cx,
                    );
                    assert_eq!(this.run.as_ref().unwrap().baseline(), "終了時保存");
                    assert!(dest.exists());
                });
            })
            .unwrap();
            wait_until(cx, timeout, "window closed after SaveAndClose", |cx| {
                let count = cx.update(|cx| cx.windows().len());
                if count == 0 {
                    Ok(())
                } else {
                    Err(format!("windows={count}"))
                }
            })
            .await;
            passed.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(done.get());
}

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn uncertain_save_ui_guard() {
    use super::{Pick, PickOutcome};
    let done = Rc::new(std::cell::Cell::new(false));
    let passed = done.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let opened = super::open(cx);
        cx.spawn(async move |cx| {
            let (main, editor) = opened.await.unwrap();
            let field = cx.update(|cx| editor.read(cx).field.clone());
            let timeout = Duration::from_secs(3);

            main.update(cx, |_, window, cx| {
                field.update(cx, |s, cx| {
                    s.select_all(window, cx);
                    s.replace_text_in_range(None, "不確定テスト", window, cx);
                });
            })
            .unwrap();
            wait_until(cx, timeout, "edited text for uncertain test", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == "不確定テスト" {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;

            // Trigger Fault::After via Pick::SaveAndClose.
            let dest = main
                .update(cx, |_, window, cx| {
                    let focus = Some(field.focus_handle(cx));
                    editor.update(cx, |this, cx| {
                        let dest = this.run.as_ref().unwrap().destination();
                        this.run.as_mut().unwrap().inject_after_fault();
                        let id = this.dialog.begin().unwrap();
                        this.complete_pick(
                            PickOutcome {
                                action: Pick::SaveAndClose,
                                ticket: id,
                                choice: Some(dest.clone()),
                                value: "不確定テスト",
                                focus,
                            },
                            window,
                            cx,
                        );
                        // 1-3: uncertain active, save disabled, baseline unchanged, window stays open.
                        assert!(this.save_uncertain());
                        assert!(!this.can_start_save());
                        assert!(
                            close_prompt(this.run.is_some(), this.save_uncertain())
                                .contains("再保存できません")
                        );
                        assert_eq!(this.run.as_ref().unwrap().baseline(), super::trial::SAMPLE);
                        // 2: Save and SaveAndClose cannot start or open OS dialog.
                        this.pick(Pick::Save, window, cx);
                        assert!(!this.dialog.busy());
                        this.pick(Pick::SaveAndClose, window, cx);
                        assert!(!this.dialog.busy());
                        // 5: Another operation updates result while uncertain warning stays active.
                        this.result = super::trial::check(&field.read(cx).value());
                        assert!(this.save_uncertain());
                        dest
                    })
                })
                .unwrap();
            assert_eq!(cx.update(|cx| cx.windows().len()), 1);
            let before = std::fs::read(&dest).unwrap();

            // 6: Re-save fails and does not modify the file.
            main.update(cx, |_, _, cx| {
                editor.update(cx, |this, _| {
                    assert!(matches!(
                        this.run.as_mut().unwrap().save(&dest, "上書き禁止"),
                        Err(super::save::Failure::Unconfirmed)
                    ));
                });
            })
            .unwrap();
            assert_eq!(std::fs::read(&dest).unwrap(), before);

            // 4 & 7: Undo restores baseline and allows explicit close.
            main.update(cx, |_, window, cx| {
                window.focus(&field.focus_handle(cx), cx);
                window.dispatch_keystroke(Keystroke::parse("ctrl-z").unwrap(), cx);
            })
            .unwrap();
            wait_until(cx, timeout, "undo back to baseline while uncertain", |cx| {
                let got = cx.update(|cx| field.read(cx).value());
                if got.as_ref() == super::trial::SAMPLE {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;
            main.update(cx, |_, window, cx| {
                assert!(editor.update(cx, |this, cx| this.request_close(window, cx)));
                assert!(editor.read(cx).save_uncertain());
            })
            .unwrap();
            passed.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(done.get());
}

#[test]
#[ignore = "requires an interactive Windows desktop"]
fn compare_window_lifecycle() {
    let done = Rc::new(std::cell::Cell::new(false));
    let passed = done.clone();
    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        let opened = super::open(cx);
        cx.spawn(async move |cx| {
            let (main, editor) = opened.await.unwrap();
            let timeout = Duration::from_secs(3);

            // Open second window via Probe::compare and verify duplicate launch is blocked.
            main.update(cx, |_, _, cx| {
                editor.update(cx, |this, cx| {
                    this.compare(cx);
                    assert!(this.other_open);
                    this.compare(cx);
                });
            })
            .unwrap();
            wait_until(cx, timeout, "second window opened", |cx| {
                let count = cx.update(|cx| cx.windows().len());
                if count == 2 {
                    Ok(())
                } else {
                    Err(format!("windows={count}"))
                }
            })
            .await;

            // Main window refuses close while second window is open.
            let second = main
                .update(cx, |_, window, cx| {
                    assert!(!editor.update(cx, |this, cx| this.request_close(window, cx)));
                    cx.windows()
                        .into_iter()
                        .find(|w| *w != main)
                        .expect("second window handle")
                })
                .unwrap();

            // Shared field edit from second window invalidates pending save in main window.
            let pending = main
                .update(cx, |_, _, cx| {
                    editor.update(cx, |this, cx| {
                        (this.dialog.begin().unwrap(), this.field.read(cx).value())
                    })
                })
                .unwrap();
            second
                .update(cx, |_, window, cx| {
                    let field = editor.read(cx).field.clone();
                    field.update(cx, |s, cx| {
                        s.select_all(window, cx);
                        s.replace_text_in_range(None, "別窓更新", window, cx);
                    });
                })
                .unwrap();
            wait_until(
                cx,
                timeout,
                "shared field updated from second window",
                |cx| {
                    let got = cx.update(|cx| editor.read(cx).field.read(cx).value());
                    if got.as_ref() == "別窓更新" {
                        Ok(())
                    } else {
                        Err(format!("value={got:?}"))
                    }
                },
            )
            .await;
            main.update(cx, |_, _, cx| {
                editor.update(cx, |this, cx| {
                    let dest = this.run.as_ref().unwrap().destination();
                    assert!(!this.finish_save(pending.0, Some(dest.clone()), &pending.1, cx));
                    assert!(!dest.exists());
                });
            })
            .unwrap();

            // Closing second window resets other_open via observe_release.
            second
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
            wait_until(
                cx,
                timeout,
                "other_open reset after closing second window",
                |cx| {
                    let (count, open) =
                        cx.update(|cx| (cx.windows().len(), editor.read(cx).other_open));
                    if count == 1 && !open {
                        Ok(())
                    } else {
                        Err(format!("windows={count}, other_open={open}"))
                    }
                },
            )
            .await;

            // Can reopen second window after closing it, then close again.
            main.update(cx, |_, _, cx| {
                editor.update(cx, |this, cx| this.compare(cx));
            })
            .unwrap();
            wait_until(cx, timeout, "second window reopened", |cx| {
                let count = cx.update(|cx| cx.windows().len());
                if count == 2 {
                    Ok(())
                } else {
                    Err(format!("windows={count}"))
                }
            })
            .await;
            let second_again = cx.update(|cx| {
                cx.windows()
                    .into_iter()
                    .find(|w| *w != main)
                    .expect("reopened second window")
            });
            second_again
                .update(cx, |_, window, _| window.remove_window())
                .unwrap();
            wait_until(cx, timeout, "reopened second window closed", |cx| {
                let (count, open) =
                    cx.update(|cx| (cx.windows().len(), editor.read(cx).other_open));
                if count == 1 && !open {
                    Ok(())
                } else {
                    Err(format!("windows={count}, other_open={open}"))
                }
            })
            .await;

            // Simulated open_other failure resets other_open and reports error message.
            main.update(cx, |_, window, cx| {
                editor.update(cx, |this, cx| {
                    this.other_open = true;
                    this.finish_compare(
                        Err(std::io::Error::other("simulated open failure").into()),
                        cx,
                    );
                    assert!(!this.other_open);
                    assert!(this.result.contains("別の画面を開けません"));
                });
                // Restore baseline and verify main window can now close.
                let field = editor.read(cx).field.clone();
                field.update(cx, |s, cx| {
                    s.select_all(window, cx);
                    s.replace_text_in_range(None, super::trial::SAMPLE, window, cx);
                });
            })
            .unwrap();
            wait_until(cx, timeout, "baseline restored for close check", |cx| {
                let got = cx.update(|cx| editor.read(cx).field.read(cx).value());
                if got.as_ref() == super::trial::SAMPLE {
                    Ok(())
                } else {
                    Err(format!("value={got:?}"))
                }
            })
            .await;
            main.update(cx, |_, window, cx| {
                assert!(editor.update(cx, |this, cx| this.request_close(window, cx)));
            })
            .unwrap();
            passed.set(true);
            cx.update(|cx| cx.quit());
        })
        .detach();
    });
    assert!(done.get());
}
