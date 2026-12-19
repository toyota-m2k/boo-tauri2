//! 画面キャプチャ保護（Android の FLAG_SECURE 相当）。
//!
//! `set_content_protection(enabled)` を frontend から呼び出すと、
//! タスク切り替え時のサムネイル表示・スクリーンショット・画面録画から
//! ウィンドウ内容を保護する。認証必須サーバーに接続している間だけ有効化する想定。
//!
//! プラットフォーム別の実装:
//! - Windows / macOS : Tauri 標準の `set_content_protected`
//!   （Windows=SetWindowDisplayAffinity, macOS=NSWindowSharingNone）
//! - Android          : Activity の Window に FLAG_SECURE を付与/解除（Kotlin 側 `setContentSecure`）
//! - iOS              : secureTextEntry な UITextField のレイヤーにウィンドウを退避させて
//!                      キャプチャ対象から除外する（iOS には FLAG_SECURE 相当が無いための定番手法）
//! - Linux            : 非対応（no-op）

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "android"))]
use tauri::Manager;

/// 画面キャプチャ保護の ON/OFF を切り替える。
///
/// `enabled = true` でキャプチャ禁止（内容を隠す）、`false` で通常表示。
#[tauri::command]
pub fn set_content_protection(
    #[allow(unused_variables)] app: tauri::AppHandle,
    #[allow(unused_variables)] enabled: bool,
) -> Result<(), String> {
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        if let Some(window) = app.get_webview_window("main") {
            window
                .set_content_protected(enabled)
                .map_err(|e| e.to_string())?;
        }
    }

    #[cfg(target_os = "android")]
    {
        // Activity は wry の JniHandle 経由で受け取る。
        // tauri 2.12 (tao 0.37) では ndk_context::android_context() が返すのは Activity ではなく
        // Application コンテキストなので、そこから MainActivity のメソッドは呼べない。
        if let Some(window) = app.get_webview_window("main") {
            window
                .with_webview(move |webview| {
                    webview
                        .jni_handle()
                        .exec(move |env, activity, _webview| {
                            android::set_secure(env, activity, enabled)
                        });
                })
                .map_err(|e| e.to_string())?;
        }
    }

    #[cfg(target_os = "ios")]
    {
        // UIKit は必ずメインスレッド（= iOS の UI スレッド）で操作する必要がある。
        // Tauri/tao の iOS イベントループはメインスレッド上で動くので run_on_main_thread で良い。
        app.run_on_main_thread(move || unsafe { ios::set_secure(enabled) })
            .map_err(|e| e.to_string())?;
    }

    Ok(())
}

#[cfg(target_os = "android")]
mod android {
    use jni::objects::{JObject, JValue};
    use jni::JNIEnv;

    /// MainActivity#setContentSecure(boolean) を JNI 経由で呼び出す。
    /// wry の JniHandle::exec から、Activity を受け取って呼ばれる。
    /// 実際の FLAG_SECURE 付与は Kotlin 側で runOnUiThread して行う
    /// （Android では UI スレッドから WindowManager を操作する必要があるため）。
    pub fn set_secure(env: &mut JNIEnv, activity: &JObject, enabled: bool) {
        if activity.is_null() {
            eprintln!("screen_guard: activity is not available");
            return;
        }
        if let Err(e) = env.call_method(
            activity,
            "setContentSecure",
            "(Z)V",
            &[JValue::Bool(enabled as u8)],
        ) {
            // Java 例外を保留したまま native から戻るとプロセスごと落ちるので、必ずクリアする。
            let _ = env.exception_clear();
            eprintln!("screen_guard: setContentSecure failed: {}", e);
        }
    }
}

#[cfg(target_os = "ios")]
mod ios {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use std::sync::Mutex;

    /// 有効化中に保持しておくオブジェクト。
    /// - `field`: secureTextEntry を持つ UITextField（+1 retain 済み）
    /// - `original_superlayer`: ウィンドウレイヤーの元の親レイヤー（復帰用, +1 retain 済み）
    struct Holder {
        field: *mut AnyObject,
        original_superlayer: *mut AnyObject,
    }
    // メインスレッドからのみ触るのでポインタ保持を許可する。
    unsafe impl Send for Holder {}

    static STATE: Mutex<Option<Holder>> = Mutex::new(None);

    unsafe fn key_window() -> *mut AnyObject {
        let app: *mut AnyObject = msg_send![class!(UIApplication), sharedApplication];
        if app.is_null() {
            return std::ptr::null_mut();
        }
        let windows: *mut AnyObject = msg_send![app, windows];
        if windows.is_null() {
            return std::ptr::null_mut();
        }
        let count: usize = msg_send![windows, count];
        for i in 0..count {
            let w: *mut AnyObject = msg_send![windows, objectAtIndex: i];
            let is_key: bool = msg_send![w, isKeyWindow];
            if is_key {
                return w;
            }
        }
        if count > 0 {
            return msg_send![windows, objectAtIndex: 0usize];
        }
        std::ptr::null_mut()
    }

    pub unsafe fn set_secure(enabled: bool) {
        let mut guard = STATE.lock().unwrap();
        if enabled {
            if guard.is_some() {
                return;
            }
            let window = key_window();
            if window.is_null() {
                return;
            }
            let window_layer: *mut AnyObject = msg_send![window, layer];
            let superlayer: *mut AnyObject = msg_send![window_layer, superlayer];
            if superlayer.is_null() {
                return;
            }

            // secureTextEntry な UITextField を作ると、内部に「キャプチャ除外レイヤー」が生成される。
            // そのレイヤー配下にウィンドウレイヤーを移動させることで、ウィンドウ全体を
            // スクリーンショット / 録画 / ミラーリングから除外できる。
            let field: *mut AnyObject = msg_send![class!(UITextField), new];
            let _: () = msg_send![field, setSecureTextEntry: true];
            let _: () = msg_send![field, setUserInteractionEnabled: false];

            let field_layer: *mut AnyObject = msg_send![field, layer];
            let field_sublayers: *mut AnyObject = msg_send![field_layer, sublayers];
            let secure_layer: *mut AnyObject = if !field_sublayers.is_null() {
                let c: usize = msg_send![field_sublayers, count];
                if c > 0 {
                    msg_send![field_sublayers, objectAtIndex: 0usize]
                } else {
                    std::ptr::null_mut()
                }
            } else {
                std::ptr::null_mut()
            };
            if secure_layer.is_null() {
                let _: () = msg_send![field, release];
                return;
            }

            // ウィンドウレイヤーがあった場所に secureField のレイヤーを差し込み、
            // ウィンドウレイヤー自体はキャプチャ除外レイヤー配下へ移す。
            let _: () = msg_send![superlayer, addSublayer: field_layer];
            let _: () = msg_send![secure_layer, addSublayer: window_layer];

            // 復帰に備えて superlayer は追加 retain（field は new で +1 済み）。
            let super_ret: *mut AnyObject = msg_send![superlayer, retain];
            *guard = Some(Holder {
                field,
                original_superlayer: super_ret,
            });
        } else if let Some(h) = guard.take() {
            let window = key_window();
            if !window.is_null() {
                let window_layer: *mut AnyObject = msg_send![window, layer];
                // ウィンドウレイヤーを元の親へ戻す。
                let _: () = msg_send![h.original_superlayer, addSublayer: window_layer];
            }
            let field_layer: *mut AnyObject = msg_send![h.field, layer];
            let _: () = msg_send![field_layer, removeFromSuperlayer];
            let _: () = msg_send![h.field, release];
            let _: () = msg_send![h.original_superlayer, release];
        }
    }
}
