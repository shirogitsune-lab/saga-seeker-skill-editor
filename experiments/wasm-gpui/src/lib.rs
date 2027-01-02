// SPDX-License-Identifier: AGPL-3.0-only
// Copyright (c) 2026 shirogitsune-lab

#![forbid(unsafe_code)]
//! Plan 1 Wasm prototype: runs the EXACT same GPUI Kit `sheet_desktop::MainWindow` view in a
//! single-threaded desktop browser (`gpui_platform_web`, WebGPU with automatic WebGL2 fallback,
//! no COOP/COEP headers required for GitHub Pages).

#![cfg(target_family = "wasm")]

use std::borrow::Cow;
use std::cell::RefCell;
use std::io::Cursor;
use std::rc::Rc;

use gpui_kit::web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
use gpui_kit::{AnyWindowHandle, AppContext, AsyncApp, Entity, TitlebarOptions, WindowOptions};
use image::{ImageFormat as DecodeFormat, ImageReader, imageops};
use sheet_app::{AppSettings, BackgroundMode, StartupDisplayMode, ThemeMode};
use sheet_core::{
    ICON_TARGET_SIZE, ImageFormat, ProfileField, StatusField, StatusRank, center_square_crop,
    encode_script_safe_json_string, validate_image_before_decode,
};
use sheet_desktop::g2_editor::ProfileCompareMode;
use sheet_desktop::shell::G1ShellState;
use sheet_desktop::{MainWindow, WebBridge, bind_shell_keys};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

const RECOVERY_STORAGE_KEY: &str = "ssse_v3_web_recovery_draft2";

#[derive(Default)]
struct BootTelemetry {
    start_called_ms: Option<f64>,
    on_finish_launching_ms: Option<f64>,
    open_window_dispatched_ms: Option<f64>,
    open_window_resolved_ms: Option<f64>,
    first_frame_ms: Option<f64>,
    requested_backend: String,
    open_window_error: Option<String>,
    wasm_panic: Option<String>,
}

struct ActiveWebApp {
    window: AnyWindowHandle,
    main_view: Entity<MainWindow>,
    async_app: AsyncApp,
}

thread_local! {
    static ACTIVE_APP: RefCell<Option<ActiveWebApp>> = const { RefCell::new(None) };
    static LAST_DOWNLOAD: RefCell<Option<(String, Vec<u8>)>> = const { RefCell::new(None) };
    static BOOT_TELEMETRY: RefCell<BootTelemetry> = RefCell::new(BootTelemetry::default());
}

fn perf_now_ms() -> f64 {
    if let Some(win) = web_sys::window()
        && let Ok(perf) = js_sys::Reflect::get(&win, &JsValue::from_str("performance"))
        && let Ok(now_fn) = js_sys::Reflect::get(&perf, &JsValue::from_str("now"))
        && let Ok(f) = now_fn.dyn_into::<js_sys::Function>()
        && let Ok(val) = f.call0(&perf)
        && let Some(ms) = val.as_f64()
    {
        return ms;
    }
    js_sys::Date::now()
}

fn sanitize_panic_info(info: &std::panic::PanicHookInfo<'_>) -> String {
    let loc_str = match info.location() {
        Some(loc) => {
            let file = loc.file();
            let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
            format!("{base}:{}:{}", loc.line(), loc.column())
        }
        None => "unknown".to_owned(),
    };
    let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "panic payload".to_owned()
    };
    format!("{loc_str}: {payload}")
}

fn install_telemetry_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let sanitized = sanitize_panic_info(info);
        BOOT_TELEMETRY.with(|slot| {
            slot.borrow_mut().wasm_panic = Some(sanitized);
        });
        console_error_panic_hook::hook(info);
    }));
}

fn opt_f64_json(v: Option<f64>) -> String {
    match v {
        Some(n) if n.is_finite() => format!("{n:.2}"),
        _ => "null".to_owned(),
    }
}

fn opt_str_json(v: Option<&str>) -> String {
    match v {
        Some(s) => String::from_utf8(encode_script_safe_json_string(s))
            .unwrap_or_else(|_| "\"\"".to_owned()),
        None => "null".to_owned(),
    }
}

/// Returns JSON-encoded boot-stage telemetry from the Rust/Wasm side (AUD-99).
#[wasm_bindgen]
pub fn get_boot_telemetry_json() -> String {
    let ready = is_gpui_ready();
    BOOT_TELEMETRY.with(|slot| {
        let t = slot.borrow();
        let req_backend = String::from_utf8(encode_script_safe_json_string(&t.requested_backend))
            .unwrap_or_else(|_| "\"auto\"".to_owned());
        format!(
            "{{\"ready\":{},\"requestedBackend\":{},\"startCalledMs\":{},\"onFinishLaunchingMs\":{},\"openWindowDispatchedMs\":{},\"openWindowResolvedMs\":{},\"firstFrameMs\":{},\"openWindowError\":{},\"wasmPanic\":{}}}",
            ready,
            req_backend,
            opt_f64_json(t.start_called_ms),
            opt_f64_json(t.on_finish_launching_ms),
            opt_f64_json(t.open_window_dispatched_ms),
            opt_f64_json(t.open_window_resolved_ms),
            opt_f64_json(t.first_frame_ms),
            opt_str_json(t.open_window_error.as_deref()),
            opt_str_json(t.wasm_panic.as_deref()),
        )
    })
}

fn trigger_browser_file_picker() {
    let Some(win) = web_sys::window() else {
        return;
    };
    let Some(doc) = win.document() else {
        return;
    };
    if let Some(el) = doc.get_element_by_id("html-file-input")
        && let Ok(input) = el.dyn_into::<web_sys::HtmlInputElement>()
    {
        input.set_value("");
        input.click();
    }
}

fn trigger_browser_download(filename: String, bytes: Vec<u8>) {
    LAST_DOWNLOAD.with(|slot| {
        *slot.borrow_mut() = Some((filename.clone(), bytes.clone()));
    });
    let Some(win) = web_sys::window() else {
        return;
    };
    let Some(doc) = win.document() else {
        return;
    };
    let u8_arr = js_sys::Uint8Array::from(bytes.as_slice());
    let parts = js_sys::Array::new();
    parts.push(&u8_arr.buffer());
    let bag = web_sys::BlobPropertyBag::new();
    bag.set_type("text/html;charset=utf-8");
    let Ok(blob) = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &bag) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Ok(el) = doc.create_element("a")
        && let Ok(anchor) = el.dyn_into::<web_sys::HtmlAnchorElement>()
    {
        anchor.set_href(&url);
        anchor.set_download(&filename);
        anchor.click();
    }
    let _ = web_sys::Url::revoke_object_url(&url);
}

fn save_local_storage(key: &str, value: &str) {
    if let Some(win) = web_sys::window()
        && let Ok(Some(storage)) = win.local_storage()
    {
        let _ = storage.set_item(key, value);
    }
}

fn clear_local_storage(key: &str) {
    if let Some(win) = web_sys::window()
        && let Ok(Some(storage)) = win.local_storage()
    {
        let _ = storage.remove_item(key);
    }
}

/// Boots the shared GPUI Kit `MainWindow` inside the single-threaded browser canvas.
/// Optional `font_bytes` (e.g. a locally served OFL/Apache Latin TTF) is registered in GPUI's
/// `WebTextSystem`, while Japanese glyphs fall back to browser fonts via `CanvasFontFallback::EmojiAndCjk`.
/// Optional `backend_pref` accepts `"webgl"`, `"webgpu"`, or `"auto"` (default).
#[wasm_bindgen]
pub fn start_gpui_web(font_bytes: Option<Vec<u8>>, backend_pref: Option<String>) {
    install_telemetry_panic_hook();
    let pref = match backend_pref.as_deref() {
        Some("webgl") => WebBackendPreference::WebGl,
        Some("webgpu") => WebBackendPreference::WebGpu,
        _ => WebBackendPreference::Auto,
    };
    let pref_label = match pref {
        WebBackendPreference::WebGl => "webgl",
        WebBackendPreference::WebGpu => "webgpu",
        WebBackendPreference::Auto => "auto",
    };
    BOOT_TELEMETRY.with(|slot| {
        let mut t = slot.borrow_mut();
        *t = BootTelemetry {
            start_called_ms: Some(perf_now_ms()),
            requested_backend: pref_label.to_owned(),
            ..BootTelemetry::default()
        };
    });

    gpui_kit::platform::web_init();

    // Single-threaded (`allow_multi_threading = false`) -> zero COOP/COEP headers needed on GitHub Pages!
    let platform = Rc::new(WebPlatform::new_with_backend_and_font_fallback(
        false,
        pref,
        CanvasFontFallback::EmojiAndCjk,
    ));

    gpui_kit::Application::with_platform(platform).run(move |cx| {
        BOOT_TELEMETRY.with(|slot| {
            slot.borrow_mut().on_finish_launching_ms = Some(perf_now_ms());
        });
        if let Some(bytes) = font_bytes
            && !bytes.is_empty()
        {
            let _ = cx.text_system().add_fonts(vec![Cow::Owned(bytes)]);
        }
        gpui_kit::init(cx);
        bind_shell_keys(cx);

        let initial_state = G1ShellState::from_settings(
            AppSettings {
                theme: ThemeMode::Light,
                basic_background: BackgroundMode::None,
                startup_display: StartupDisplayMode::Windowed,
            },
            false,
        );
        let bridge = WebBridge {
            request_open: Some(Rc::new(trigger_browser_file_picker)),
            download_html: Some(Rc::new(trigger_browser_download)),
            save_recovery: Some(Rc::new(|payload| {
                save_local_storage(RECOVERY_STORAGE_KEY, &payload);
            })),
            clear_recovery: Some(Rc::new(|| {
                clear_local_storage(RECOVERY_STORAGE_KEY);
            })),
        };
        let opts = WindowOptions {
            titlebar: Some(TitlebarOptions {
                title: Some("Saga & Seeker Character Sheet Editor Web (試作)".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        BOOT_TELEMETRY.with(|slot| {
            slot.borrow_mut().open_window_dispatched_ms = Some(perf_now_ms());
        });
        let open_task = gpui_kit::open_window(opts, cx, move |window, cx| {
            cx.new(|cx| MainWindow::new_for_web(initial_state, bridge, window, cx))
        });

        cx.spawn(async move |async_app| match open_task.await {
            Ok((window, main_view)) => {
                let resolved_ms = perf_now_ms();
                let handle_app = async_app.clone();
                ACTIVE_APP.with(|slot| {
                    *slot.borrow_mut() = Some(ActiveWebApp {
                        window,
                        main_view,
                        async_app: handle_app,
                    });
                });
                BOOT_TELEMETRY.with(|slot| {
                    let mut t = slot.borrow_mut();
                    t.open_window_resolved_ms = Some(resolved_ms);
                    t.first_frame_ms = Some(perf_now_ms());
                });
                web_sys::console::log_1(&JsValue::from_str(
                    "[SSSE-WEB] GPUI Kit MainWindow initialized (Plan 1 shared view)",
                ));
            }
            Err(err) => {
                let msg = format!("{err:#}");
                BOOT_TELEMETRY.with(|slot| {
                    slot.borrow_mut().open_window_error = Some(msg.clone());
                });
                web_sys::console::error_1(&JsValue::from_str(&format!(
                    "[SSSE-WEB] Failed to open GPUI WebWindow: {msg}"
                )));
            }
        })
        .detach();
    });
}

#[wasm_bindgen]
pub fn is_gpui_ready() -> bool {
    ACTIVE_APP.with(|slot| slot.borrow().is_some())
}

/// Focuses the live GPUI Kit `読み仮名（任意）` input widget on the canvas so browser keyboard
/// and text input events flow through GPUI's real input handler (not the test API).
#[wasm_bindgen]
pub fn focus_name_reading_input() -> Result<String, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow is not initialized yet"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        app.window
            .update(&mut async_app, |_, window, cx| {
                view.update(cx, |m, cx| m.focus_name_reading_input(window, cx));
            })
            .map_err(|e| JsValue::from_str(&format!("focus update failed: {e}")))?;
        Ok("ok".to_owned())
    })
}

/// Loads raw HTML bytes into the LIVE shared GPUI Kit `MainWindow` (never rendered as DOM!).
#[wasm_bindgen]
pub fn load_html_bytes(filename: &str, bytes: &[u8]) -> Result<String, JsValue> {
    let fname = filename.to_owned();
    let raw = bytes.to_vec();
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow is not initialized yet"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let res = app
            .window
            .update(&mut async_app, |_, window, cx| {
                view.update(cx, |m, cx| m.open_sheet_from_bytes(fname, raw, window, cx))
            })
            .map_err(|e| JsValue::from_str(&format!("window update failed: {e}")))?;
        res.map(|()| "ok".to_owned())
            .map_err(|e| JsValue::from_str(&e))
    })
}

/// Returns JSON snapshot of the LIVE shared GPUI Kit `MainWindow` / `SheetWorkspace` state.
#[wasm_bindgen]
pub fn get_ui_snapshot() -> Result<String, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow is not initialized yet"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let json = app
            .window
            .update(&mut async_app, |_, _, cx| {
                let m = view.read(cx);
                let Some(ws_ent) = m.workspace_entity() else {
                    return "{\"loaded\":false}".to_owned();
                };
                let w = ws_ent.read(cx);
                let s = w.session();
                let cmp = match w.compare_mode() {
                    ProfileCompareMode::Hidden => "Hidden",
                    ProfileCompareMode::InlineThreePane => "InlineThreePane",
                    ProfileCompareMode::DetachedWindow => "DetachedWindow",
                };
                let esc = |v: &str| {
                    String::from_utf8(sheet_core::encode_script_safe_json_string(v))
                        .unwrap_or_else(|_| "\"\"".to_owned())
                };
                format!(
                    "{{\"loaded\":true,\"dirty\":{},\"wholeSheetReadOnly\":{},\"compareMode\":{},\"name\":{},\"nameReading\":{},\"basicSettings\":{},\"strength\":{},\"generation\":{}}}",
                    w.dirty(),
                    s.verified_baseline().sheet().whole_sheet_read_only(),
                    esc(cmp),
                    esc(s.name_value().unwrap_or("")),
                    esc(s.name_reading_value().unwrap_or("")),
                    esc(s.profile_value(ProfileField::BasicSettings).unwrap_or("")),
                    esc(s.status_rank(StatusField::Strength).map(StatusRank::as_str).unwrap_or("")),
                    esc(&format!("{:?}", w.generation())),
                )
            })
            .map_err(|e| JsValue::from_str(&format!("snapshot failed: {e}")))?;
        Ok(json)
    })
}

/// Applies edits to the LIVE shared `SheetWorkspace` (for deterministic NR-08 browser verification).
#[wasm_bindgen]
pub fn apply_web_edits(
    name: &str,
    name_reading: &str,
    basic_settings: &str,
    strength_rank: &str,
) -> Result<String, JsValue> {
    let rank =
        StatusRank::parse(strength_rank).ok_or_else(|| JsValue::from_str("invalid status rank"))?;
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow is not initialized yet"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let res = app
            .window
            .update(&mut async_app, |_, _, cx| -> Result<(), String> {
                let ws_ent = view
                    .read(cx)
                    .workspace_entity()
                    .ok_or_else(|| "no sheet loaded".to_owned())?;
                ws_ent.update(cx, |w, cx| -> Result<(), String> {
                    w.edit_name(name).map_err(|e| e.to_string())?;
                    if !name_reading.is_empty() {
                        w.edit_name_reading(name_reading)
                            .map_err(|e| e.to_string())?;
                    }
                    w.edit_profile_field(ProfileField::BasicSettings, basic_settings)
                        .map_err(|e| e.to_string())?;
                    w.edit_status_rank(StatusField::Strength, rank)
                        .map_err(|e| e.to_string())?;
                    cx.notify();
                    Ok(())
                })
            })
            .map_err(|e| JsValue::from_str(&format!("window update failed: {e}")))?;
        res.map(|()| "ok".to_owned())
            .map_err(|e| JsValue::from_str(&e))
    })
}

#[wasm_bindgen]
pub fn trigger_undo() -> Result<bool, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow not ready"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let res = app
            .window
            .update(&mut async_app, |_, _, cx| -> Result<bool, String> {
                let ws = view
                    .read(cx)
                    .workspace_entity()
                    .ok_or_else(|| "no sheet".to_owned())?;
                ws.update(cx, |w, cx| {
                    let ok = w.undo().map_err(|e| e.to_string())?;
                    cx.notify();
                    Ok(ok)
                })
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        res.map_err(|e| JsValue::from_str(&e))
    })
}

#[wasm_bindgen]
pub fn trigger_redo() -> Result<bool, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow not ready"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let res = app
            .window
            .update(&mut async_app, |_, _, cx| -> Result<bool, String> {
                let ws = view
                    .read(cx)
                    .workspace_entity()
                    .ok_or_else(|| "no sheet".to_owned())?;
                ws.update(cx, |w, cx| {
                    let ok = w.redo().map_err(|e| e.to_string())?;
                    cx.notify();
                    Ok(ok)
                })
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        res.map_err(|e| JsValue::from_str(&e))
    })
}

#[wasm_bindgen]
pub fn toggle_inline_compare() -> Result<String, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow not ready"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let mode = app
            .window
            .update(&mut async_app, |_, _, cx| {
                let Some(ws) = view.read(cx).workspace_entity() else {
                    return "None".to_owned();
                };
                ws.update(cx, |w, cx| {
                    w.toggle_inline_compare();
                    cx.notify();
                    format!("{:?}", w.compare_mode())
                })
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(mode)
    })
}

/// Renders the edited sheet via `MainWindow::trigger_web_download`, triggering browser download
/// and returning the exact HTML byte array for cross-platform NR-08 verification.
#[wasm_bindgen]
pub fn export_edited_html_bytes() -> Result<Vec<u8>, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow not ready"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let res = app
            .window
            .update(&mut async_app, |_, _, cx| {
                view.update(cx, |m, cx| m.trigger_web_download(cx))
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        res.map_err(|e| JsValue::from_str(&e))
    })
}

/// Saves `SSSE-DRAFT-2` recovery payload into browser `localStorage` and returns it.
#[wasm_bindgen]
pub fn save_web_recovery() -> Result<String, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow not ready"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let payload = app
            .window
            .update(&mut async_app, |_, _, cx| -> Result<String, String> {
                let ws = view
                    .read(cx)
                    .workspace_entity()
                    .ok_or_else(|| "no sheet".to_owned())?;
                Ok(ws.read(cx).export_recovery_payload())
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))?
            .map_err(|e| JsValue::from_str(&e))?;
        save_local_storage(RECOVERY_STORAGE_KEY, &payload);
        Ok(payload)
    })
}

/// Restores `SSSE-DRAFT-2` recovery payload from browser `localStorage` into the active workspace.
#[wasm_bindgen]
pub fn restore_web_recovery(payload: &str) -> Result<String, JsValue> {
    ACTIVE_APP.with(|slot| {
        let borrow = slot.borrow();
        let Some(app) = borrow.as_ref() else {
            return Err(JsValue::from_str("GPUI WebWindow not ready"));
        };
        let view = app.main_view.clone();
        let mut async_app = app.async_app.clone();
        let res = app
            .window
            .update(&mut async_app, |_, _, cx| -> Result<(), String> {
                let ws = view
                    .read(cx)
                    .workspace_entity()
                    .ok_or_else(|| "no sheet".to_owned())?;
                ws.update(cx, |w, cx| {
                    w.apply_recovery_payload(payload)
                        .map_err(|e| e.to_string())?;
                    cx.notify();
                    Ok(())
                })
            })
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        res.map(|()| "ok".to_owned())
            .map_err(|e| JsValue::from_str(&e))
    })
}

#[wasm_bindgen]
pub fn clear_web_recovery() {
    clear_local_storage(RECOVERY_STORAGE_KEY);
}

/// Pre-decode validates, decodes PNG/JPEG/WebP, crops to square, and resizes to 512×512 RGBA8
/// inside Wasm (returns raw 512×512 RGBA bytes for browser Canvas `toBlob('image/webp', 0.90)`
/// comparison against Windows `LibwebpEncoder`).
#[wasm_bindgen]
pub fn decode_crop_resize_512_rgba(input_bytes: &[u8]) -> Result<Vec<u8>, JsValue> {
    let info = validate_image_before_decode(input_bytes, None)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let crop = center_square_crop(info.width, info.height)
        .map_err(|e| JsValue::from_str(&e.to_string()))?;
    let fmt = match info.format {
        ImageFormat::Png => DecodeFormat::Png,
        ImageFormat::Jpeg => DecodeFormat::Jpeg,
        ImageFormat::Webp => DecodeFormat::WebP,
    };
    let mut reader = ImageReader::new(Cursor::new(input_bytes));
    reader.set_format(fmt);
    let dyn_img = reader
        .decode()
        .map_err(|e| JsValue::from_str(&format!("decode failed: {e}")))?;
    let cropped = dyn_img.crop_imm(crop.x, crop.y, crop.side, crop.side);
    let rgba = cropped.into_rgba8();
    let resized = imageops::resize(
        &rgba,
        ICON_TARGET_SIZE,
        ICON_TARGET_SIZE,
        imageops::FilterType::Lanczos3,
    );
    Ok(resized.into_raw())
}
