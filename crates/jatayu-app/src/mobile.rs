//! The phone shell.
//!
//! Either of two things, as the person chose at setup. A **remote client**:
//! the vault, its search index, the models and every background task -- mail
//! sync, the routines, the briefs -- stay on the computer this phone has
//! paired with; this process holds a connection to it and one full-screen
//! window, and every command the interface runs goes to the other computer
//! through [`crate::remote`], exactly as it does for a desktop window looking
//! at a vault elsewhere. Or the **keeper of its own vault**: the service runs
//! in this process, as it does on a computer, with what a phone cannot do
//! said once (`jatayu_service::host::Capabilities::PHONE`), pages drawn and
//! printed by the phone's own web view (`phone::pages`), backups written to a
//! folder the person picked (`phone::folders`, Android), and the work done
//! while the app is closed in the time the system hands out
//! (`phone::background`). See `docs/plans/phone-own-vault.md`.
//!
//! What the desktop shell has and this does not: the tray, the OS-wide keys,
//! the small windows that work over other applications, a second instance to
//! turn away, app windows, serving a vault, the desktop's screen time
//! collectors, recording a meeting. The interface is told
//! (`Bootstrap::mobile`) and leaves them alone.
//!
//! What it does have of the desktop's: talking to the assistant, reading
//! aloud and dictating. Their transports (`voice`, `listen`, `dictation`,
//! `audio`) are the desktop's own, on this phone's microphone and speaker,
//! with the session at the other end of the connection -- and, when the
//! person chooses it here, with the phone's own recogniser and voice
//! (`device_speech`).
//!
//! And what only a phone has: its own app usage sent to Screen time, Screen
//! time's limits enforced on it, and its health data sent to Health -- the
//! `jatayu-phone` plugin reading and applying natively, and [`crate::phone`]
//! syncing with the computer over this same connection. And Face ID or a
//! fingerprint before the app shows anything ([`crate::applock`]), and the
//! system's own notifications, which `jatayu-phone` shows and the computer's
//! pushes through Apple reach ([`phone::notify_shell`]).
//!
//! See `docs/mobile.md` for building and testing it.

// What only this system needs, picked once: for its window, the Android
// context cpal asks for or an iPhone's edge-to-edge layout; and for backups,
// the folder a person picks, which only Android hands out.
#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use self::android as platform;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "ios")]
use self::ios as platform;

use std::sync::Arc;
use tauri::Manager;

use crate::state::AppState;
use crate::{
    applock, audio, commands, device_speech, dictation, events, handoff, listen, navigation,
    notice, oauth_catch, phone, protocol, voice, webview_locks,
};

/// The one window's label: the desktop's main window's, so the interface and
/// `capabilities/` need not tell them apart.
pub(crate) use crate::MAIN_WINDOW as MAIN;

/// A phone has no child process to run before logging starts.
pub fn before_logging() {}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // Every frame of the window. See `webview_locks`.
        .plugin(webview_locks::plugin())
        // The phone's own half, native: app usage, the focus guard, health
        // data. Called from Rust only (`phone`), never from the page.
        .plugin(jatayu_phone::init())
        .manage(AppState::new())
        .setup(|app| {
            // Before anything reads a setting: the paired computers and their
            // tokens live in the app's private storage, which only the
            // platform can name. See `jatayu_vault::set_app_dirs`.
            let path = app.path();
            jatayu_vault::set_app_dirs(path.app_config_dir()?, path.app_data_dir()?);
            // Before a vault is opened: a phone's environment names no cache
            // folder, and uploads and open copies are kept in one.
            jatayu_os::file::set_user_cache(path.app_cache_dir()?);
            // Where what is shared is written, emptied of the last run's.
            handoff::start(app.handle());

            let config = app
                .config()
                .app
                .windows
                .iter()
                .find(|w| w.label == MAIN)
                .cloned()
                .ok_or("tauri.conf.json has no main window")?;
            let builder = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            let window = webview_locks::window(builder)
                // Never anywhere but the interface itself -- see `navigation`.
                .on_navigation(navigation::guard(navigation::dev_url(app.handle())))
                .on_new_window(navigation::new_window(app.handle().clone(), MAIN))
                .build()?;
            platform::window_built(&window);

            // What this host is, told to the service once before anything
            // runs in it: what a phone cannot do, and how it draws, prints
            // and keeps backups. See `jatayu_service::host`.
            jatayu_service::host::set_capabilities(jatayu_service::host::Capabilities::PHONE);
            jatayu_service::host::pages::set_renderer(Arc::new(phone::pages::PhoneRenderer::new(
                app.handle().clone(),
            )));
            jatayu_service::host::reader::set_reader(Arc::new(phone::reader::PhoneReader::new(
                app.handle().clone(),
            )));
            platform::install_folder_access(app.handle());
            jatayu_service::host::network::set_network(Arc::new(phone::network::PhoneNetwork(
                app.handle().clone(),
            )));

            // The connection's events task re-raises the server's remarks
            // through this, as the desktop's does; a vault this phone keeps
            // raises its own through it. See `remote`.
            let state = app.state::<AppState>();
            state.set_sink(Arc::new(events::WindowSink::new(app.handle().clone())));
            // The scheduler, the jobs loop and the mail supervisor, for a
            // vault this phone keeps; idle while there is none or the app
            // looks at a computer's. See `loops`.
            crate::loops::start(&state.service());
            // The phone's own half: its settings, and the sync that sends
            // what it saw to the computer and hands the guard its limits --
            // the first shortly, then every ten minutes. Started before the
            // background channel so a queued pass always finds its `Shell`.
            // See `phone`.
            phone::start(app.handle());
            // A vault this phone keeps, opened and unlocked with the key the
            // phone kept, before the page asks: a background launch may never
            // run the page's script. After `phone::start`, whose settings say
            // whether it is set aside. See `phone::local`.
            phone::local::open_at_start(app.handle());
            // The phone's own audio player, watched before the page can load
            // anything into it. See `phone::player`.
            phone::player::start(app.handle());
            // A session on the lock screen, and what is pressed there. See
            // `phone::sitting`.
            phone::sitting::start(app.handle());
            // The same session, recorded in Apple Health on an iPhone. See
            // `phone::workout_shell`.
            phone::workout_shell::start(app.handle());
            // The time the system hands out while the app is closed. See
            // `phone::background`.
            phone::background::start(app.handle());
            // Whether the app starts locked, before the page can ask. See
            // `applock`.
            applock::start(app.handle());
            // What this phone hears and speaks with, when that is its own
            // choice, and the recogniser and voices it came with. See
            // `device_speech`.
            device_speech::install(app.handle());
            // What keeps a conversation, a reading and a dictation going with
            // the phone locked, on Android. See `audio::platform`.
            audio::platform::install(app.handle());
            // The conversation shown live outside the app -- the Dynamic
            // Island, Android's status bar -- and its Mute and End. See
            // `voice::live`.
            voice::install_live(app.handle());
            // The number on the app's icon, as the desktop's Dock has it.
            // See `phone::badge`.
            phone::badge::start(app.handle());
            // A test script's way in, where no WebDriver reaches: the iOS
            // simulator. See `drive`.
            #[cfg(feature = "drive")]
            crate::drive::start(app.handle());
            Ok(())
        })
        .register_asynchronous_uri_scheme_protocol("jatayu", |ctx, request, responder| {
            protocol::handle(ctx.app_handle(), request, responder);
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            // A vault this phone keeps itself. See `phone::local`.
            commands::vault::create_vault,
            commands::vault::open_vault,
            // Bringing a vault back from a backup, and opening it here.
            commands::restore::look_at_backup,
            commands::restore::restore_backup,
            commands::restore::restore_progress,
            commands::restore::cancel_restore,
            commands::restore::switch_vault,
            commands::restore::other_vaults,
            commands::call,
            commands::list_remotes,
            commands::connect_remote,
            commands::reconnect_remote,
            commands::disconnect_remote,
            commands::forget_remote,
            commands::set_lends_desk,
            // A server holding several people: signing in by name, joining
            // with an invitation, and this phone's half of the key that opens
            // the vault after the server restarts (kept in the private
            // tokens file, see `remotes`).
            commands::connect_remote_login,
            commands::enroll_remote,
            commands::remote_can_recover,
            commands::recover_remote,
            commands::enable_remote_unlock,
            commands::disable_remote_unlock,
            // When the server restarts: how it reaches this person while
            // their vault is locked -- the phone's gap, since a closed app is
            // told nothing. The server answers these itself.
            commands::get_wake_contact,
            commands::set_wake_contact,
            commands::rotate_wake_topic,
            commands::test_wake_contact,
            // A sign-in whose code this phone catches on its own loopback
            // address, the page shown in the system's sign-in sheet. See
            // `oauth_catch`.
            oauth_catch::oauth_catch_begin,
            oauth_catch::oauth_open,
            oauth_catch::oauth_catch_wait,
            oauth_catch::oauth_catch_cancel,
            commands::put_blob,
            // One chunk of a file upload from the page -- raw bytes, as
            // `put_blob` is. Both a phone's own vault and the computer's use it.
            commands::upload_chunk,
            // Giving files out through the share sheet: the desktop's commands
            // of the same names, and a page made into a PDF to print. See
            // `handoff`.
            handoff::export_files,
            handoff::save_export,
            handoff::save_mail_part,
            handoff::save_text,
            handoff::save_blob,
            handoff::share_page_as_pdf,
            commands::send_message,
            notice::post_notification,
            // Talking to the assistant: this phone's microphone and speaker,
            // the computer's models and turn. See `voice` and
            // `jatayu_server::voice`.
            voice::voice_start,
            voice::voice_stop,
            voice::voice_set_muted,
            voice::voice_set_screen,
            // Reading mail and articles aloud, and dictating: the same
            // transports as the desktop's, on this phone's speaker and
            // microphone. See `listen`, `dictation`.
            listen::listen_start,
            listen::listen_pause,
            listen::listen_resume,
            listen::listen_skip,
            listen::listen_speed,
            listen::listen_stop,
            dictation::dictation_start,
            dictation::dictation_stop,
            dictation::dictation_cancel,
            // What this phone hears and speaks with. See `device_speech`.
            device_speech::device_speech,
            device_speech::set_device_speech,
            device_speech::say_on_device,
            // The phone's own half, for its settings page: its app usage,
            // the focus guard and its health data. A phone's alone -- see
            // `build.rs` -- and `phone`.
            phone::commands::phone_status,
            phone::commands::phone_enable,
            phone::commands::phone_permission,
            phone::commands::phone_sync,
            phone::commands::phone_health_reset,
            phone::commands::phone_pick_apps,
            phone::commands::phone_set_device,
            // The calendars already on this phone. See `phone::calendars`.
            phone::calendars_shell::phone_calendars,
            phone::calendars_shell::phone_calendars_allow,
            phone::calendars_shell::phone_calendars_choose,
            // The people already on this phone. See `phone::contacts`.
            phone::contacts_shell::phone_contacts,
            phone::contacts_shell::phone_contacts_allow,
            phone::contacts_shell::phone_contacts_keep,
            // The status bar, in the theme's light or dark.
            phone::commands::phone_set_appearance,
            // The camera, for the code another computer shows to pair with.
            phone::commands::phone_scan_code,
            // A folder on this phone for backups. See `phone::folders`.
            phone::commands::phone_pick_folder,
            phone::commands::phone_microphone,
            phone::commands::phone_mobile_downloads,
            phone::commands::set_phone_mobile_downloads,
            // This phone's notifications, shown by the system, and how the
            // computer reaches it. See `phone::notify_shell`.
            phone::notify_shell::phone_notify,
            phone::notify_shell::set_phone_notify,
            phone::notify_shell::set_phone_preview,
            phone::notify_shell::set_phone_reminders,
            phone::notify_shell::sync_phone_notify,
            phone::notify_shell::take_opened_notification,
            phone::notify_shell::clear_notifications,
            // A call answered on the phone's system call screen, and the last
            // call event the page may have missed. See `phone::calls`.
            phone::calls::phone_take_call,
            // The session under way, put on the lock screen. See
            // `phone::sitting`.
            phone::sitting::phone_show_sitting,
            phone::sitting::phone_sitting_presses,
            // Workouts recorded in Apple Health, on an iPhone. See
            // `phone::workout_shell`.
            phone::workout_shell::phone_workout_status,
            phone::workout_shell::set_phone_workouts,
            phone::workout_shell::phone_follow_workout,
            // Podcasts and recordings, played by the phone's own player. See
            // `phone::player`.
            phone::player::shell::player_order,
            phone::player::shell::player_snapshot,
            // The icon's badge: the desktop's command of the same name, for
            // the Home Screen. See `phone::badge`.
            phone::badge::set_badge,
            // The custom keyboard: mint its narrow token and keep its
            // connection where the keyboard process reads it.
            phone::commands::keyboard_status,
            phone::commands::keyboard_setup,
            phone::commands::keyboard_open_settings,
            phone::commands::keyboard_clear,
            // This app's page in the phone's settings.
            phone::commands::open_app_settings,
            // Who is holding the phone, asked before anything is shown. See
            // `applock`.
            applock::commands::app_lock_status,
            applock::commands::app_lock_unlock,
            applock::commands::app_lock_returned,
            applock::commands::app_lock_now,
            applock::commands::app_lock_set,
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Jatayu")
        .run(platform::on_event);
}
