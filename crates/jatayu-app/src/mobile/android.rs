//! The phone shell on Android.

use std::sync::Arc;

use tauri::{AppHandle, WebviewWindow};

use crate::phone;

/// Backups go to a folder the person picked, which the service asks for here.
pub fn install_folder_access(app: &AppHandle) {
    jatayu_service::host::folders::set_folder_access(Arc::new(phone::folders::PhoneFolders::new(
        app.clone(),
    )));
}

/// What a freshly built window needs on Android: the context cpal asks for.
pub fn window_built(window: &WebviewWindow) {
    android_context(window);
}

/// Hand `ndk-context` the Java VM and the application's Context, once.
///
/// cpal's AAudio backend asks it for them to find the microphone and the
/// speaker, and panics when nobody has said -- "android context was not
/// initialized" -- which took talking to the assistant down with it. Tauri
/// drives Android through its own JNI glue and never says, so this does, as
/// soon as the window's webview exists. The application's Context rather
/// than the activity's: it outlives any one activity, and the reference is
/// held for the life of the process.
fn android_context(window: &tauri::WebviewWindow) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    let set = window.with_webview(|webview| {
        webview.jni_handle().exec(|env, activity, _webview| {
            ONCE.call_once(|| {
                let context = env
                    .call_method(
                        activity,
                        "getApplicationContext",
                        "()Landroid/content/Context;",
                        &[],
                    )
                    .and_then(|value| value.l());
                let (Ok(vm), Ok(context)) = (env.get_java_vm(), context) else {
                    tracing::warn!("audio: the Android context could not be found");
                    return;
                };
                let Ok(context) = env.new_global_ref(context) else { return };
                // SAFETY: the VM pointer is this process's own, and a global
                // reference is valid on every thread; it is never released
                // (forgotten below), so what ndk-context hands out outlives
                // every use of it.
                unsafe {
                    ndk_context::initialize_android_context(
                        vm.get_java_vm_pointer().cast(),
                        context.as_obj().as_raw().cast(),
                    );
                }
                std::mem::forget(context);
            });
        });
    });
    if let Err(e) = set {
        tracing::warn!(error = %e, "audio: the webview was not there to find the Android context through");
    }
}

/// Nothing opens the app by a link here: a notification carries its own
/// address.
pub(super) fn on_event(_app: &tauri::AppHandle, _event: tauri::RunEvent) {}
