//! The desktop shell: a main window and the small windows over other
//! applications, a tray, OS-wide keys, and this vault served to other machines.
//! The phone's is `mobile`.

use tauri::{Emitter, Manager, WindowEvent};

use crate::badge::Badge;
use crate::state::AppState;
use crate::tray::Tray;
use crate::{MAIN_WINDOW, talk};
use crate::{
    appicons, askcard, browserext, capture, clipboard, commands, desk, device_speech, dictation,
    events, files, frame, going, handoff, health, hotkey, launch, listen, login, machine_config,
    meeting, microphone, micwatch, mirror, modelserver, navigation, notice, oauth_catch, offers,
    overlay, panel, player, protocol, remote, screenlock, screentime, transfer, tray, updates,
    voice, voicetyping, wake, webview_locks, windowlock, windows, writing,
};

mod os;
pub(crate) use os::shows;

/// Asks the interface to write pending edits and then close the window.
/// Its other half is `commands::desktop::furniture::ready_to_close`.
pub const SAVE_AND_CLOSE: &str = "jatayu://save-and-close";

/// How long the window waits for the interface to finish saving before it
/// closes anyway. Generous for a handful of local writes, and short enough
/// that a wedged interface does not read as an app that will not quit.
pub(crate) const CLOSE_GRACE: std::time::Duration = std::time::Duration::from_secs(3);

/// Everything done once Tauri is up: the main window, the sink that carries the service's
/// events to it, then each desktop feature and the background tasks, in the order they
/// depend on one another.
fn desktop_setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // The window, from its entry in `tauri.conf.json` -- marked
    // `create: false` so that it is built here, where it can be told
    // to go without the system's title bar everywhere but macOS. See
    // `frame`.
    let handle = app.handle().clone();
    // Before any window: what the process is to the desktop.
    windows::identity::process();
    // Which kind of desktop this is, which is asked of GDK and so only here:
    // where a window goes depends on it.
    writing::detect(&handle);
    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == MAIN_WINDOW)
        .cloned()
        .ok_or("tauri.conf.json has no main window")?;
    // Where it was when the app last ran. See `windows::keep`.
    let put = tauri::async_runtime::block_on(windows::keep::place_for(&handle, MAIN_WINDOW));
    config.center &= !windows::keep::places(put.as_ref(), &handle);
    // Started at sign-in, or by an app's own icon: no main window until it is
    // asked for. See `launch`.
    let hidden = launch::starts_hidden();
    config.visible &= !hidden;
    let builder =
        webview_locks::window(tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?);
    let main = frame::frame(windows::keep::build(builder, put.as_ref(), &handle))
        // Never anywhere but the interface itself -- see `navigation`.
        .on_navigation(navigation::guard(navigation::dev_url(app.handle())))
        .on_new_window(navigation::new_window(app.handle().clone(), crate::MAIN_WINDOW))
        .build()?;
    if hidden {
        windows::keep::built_hidden(&handle, &main, put.as_ref());
        // Maximising a hidden window shows it on some systems.
        let _ = main.hide();
        login::settle(&handle);
    } else {
        windows::keep::built(&handle, &main, put.as_ref());
    }
    launch::forget_update();
    // Whether anything will draw a tray icon, which closing the window and
    // starting hidden both count on. See `tray::host`.
    tray::host::watch(&handle);
    // A login item left naming a program that has since moved, and the same
    // for the apps' own icons.
    login::refresh();
    tauri::async_runtime::spawn_blocking(appicons::refresh);

    // Whatever a crash left of another computer's files, made to open here.
    remote::copies::wipe_all();
    // The service exists before Tauri does -- `AppState` builds it --
    // but it cannot emit anywhere until there is an app to emit
    // through. This is the earliest moment that handle exists.
    app.state::<AppState>().set_sink(std::sync::Arc::new(events::WindowSink::new(handle.clone())));
    // Revoke any tokens minted for the retired Health Auto Export push. See
    // `health.rs`.
    health::cleanup_legacy_tokens(&handle);
    #[cfg(feature = "drive")]
    crate::drive::start(&handle);
    // The OS-wide key to the palette. A desktop that refuses it is the
    // ordinary case on Wayland, so this is not a failure to report:
    // the settings pane says whether it was granted, and the tray is
    // the way in regardless. See `hotkey`.
    hotkey::install(&handle);
    // Another application taking the microphone is the second way a
    // call is noticed, beside the calendar. See `micwatch`.
    micwatch::spawn(&handle);
    // Where the models run: here, where other programs on this computer may
    // use them too, or on a model server. Before anything loads one. See
    // `modelserver`.
    modelserver::install(&handle);
    // Whether what the microphone hears is checked for the owner's
    // voice: this computer's setting, told to the service. See
    // `microphone`.
    microphone::install(&handle);
    // What this computer hears and speaks with, when that is its own choice,
    // and the recogniser and voices its system came with. See `device_speech`.
    device_speech::install(&handle);
    // Whether the screen is locked, behind which nobody talks to the
    // assistant. See `screenlock`.
    screenlock::install(&handle);
    // Listening for the assistant's name, when that is switched on,
    // whenever nothing else needs the microphone. See `wake`.
    wake::install(&handle);
    // Which app has focus, sent as screen time, and the door the
    // browser and GNOME extensions send theirs through. See
    // `screentime`.
    screentime::spawn(&handle);
    // Whether there is a newer version than this one. See `updates`.
    updates::spawn(&handle);
    // The browser extension's folder, brought up to this version. See
    // `browserext`.
    browserext::spawn(&handle);
    let service = app.state::<AppState>().service();
    // What this computer's desktop can do for the assistant -- open
    // a link, pause the music, ring a timer -- handed to the local
    // service and to no other: a window on a vault on another
    // computer, and a server, have none of it. See `desk`.
    desk::install(&handle, &service);
    // The assistant's questions on the panel. See `askcard`.
    askcard::install(&handle, &service);
    // The scheduler, the jobs loop and the mail supervisor, as the
    // phone starts them for a vault of its own. See `loops`.
    crate::loops::start(&service);
    // Keeps the tray's optional "current/next meeting" line current
    // between whatever else would rebuild it -- a calendar sync
    // (`events::WindowSink::changed`), a lock
    // (`events::WindowSink::lock_state`) -- since nothing else
    // notices a minute of plain clock time passing. `Tray::refresh`
    // is the no-op this costs on every other tick: it does nothing
    // at all unless an icon is on screen and the line is turned on.
    //
    // The icon's badge rides the same tick, for the same reason and
    // two of its own: "due today" rolls over at midnight, and a
    // background mail sync writes without announcing a change. Also
    // a no-op unless something is chosen to count -- see
    // `Badge::tick`.
    let tray_handle = handle.clone();
    tauri::async_runtime::spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(60));
        // `Burst`, the default, would fire a minute's worth of
        // rebuilds back to back after the process was asleep for a
        // while -- a laptop closed overnight -- for no benefit over
        // the one rebuild that actually matters once it wakes.
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            ticker.tick().await;
            tray_handle.state::<Tray>().schedule_refresh(&tray_handle);
            tray_handle.state::<Badge>().tick(&tray_handle);
            windows::keep::tick(&tray_handle);
        }
    });
    // Started by an app's own icon: that app, once all of the above is in
    // place.
    if let Some(section) = launch::app_to_open() {
        let app = handle.clone();
        tauri::async_runtime::spawn(async move {
            let how = windows::Open { focus: true, token: launch::asked().token.clone() };
            if let Err(e) = windows::open(&app, section, how).await {
                tracing::warn!(error = %e.message, section, "an app’s window could not open");
            }
        });
    }
    Ok(())
}

/// Where it is noted that the person has been told Jatayu goes on.
const STILL_RUNNING: &str = "still-running.json";

/// The first time an app's window is closed with the main one not showing:
/// say once that Jatayu is still running, and where Quit is. Only while the
/// tray icon is up, which is where.
fn say_still_running(app: &tauri::AppHandle) {
    let going = app.state::<AppState>().is_going();
    if going || windows::main_shows(app) || !app.state::<Tray>().is_showing() {
        return;
    }
    if machine_config::load::<bool>(STILL_RUNNING) {
        return;
    }
    if let Err(e) = machine_config::save(STILL_RUNNING, &true) {
        tracing::warn!(error = %e, "could not note that it was said");
    }
    let body = format!("To quit, use Jatayu’s icon in the {}.", tray::PLACE);
    notice::show(app, "still-running", "Jatayu is still running", &body, &[]);
}

/// What closing or destroying a window means here: the small popups hide, an app window
/// closes alone, and the main window hides to the tray or saves, locks and goes.
fn desktop_window_event(window: &tauri::Window, event: &WindowEvent) {
    if matches!(event, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
        voice::window_closing(window.app_handle(), window.label());
        listen::window_closing(window.app_handle(), window.label());
        dictation::window_closing(window.app_handle(), window.label());
    }
    windows::keep::on_window_event(window, event);
    // The panel remembers where the person drags it: its moves are
    // weighed there, and only a drag's are kept. See `panel::window`.
    if let WindowEvent::Moved(at) = event
        && window.label() == panel::window::LABEL
    {
        panel::window::moved(window.app_handle(), *at);
    }
    // Writing help's popup is not the application: closing it is
    // dismissing it, and it goes when the main window does, or a
    // hidden popup would keep the process alive with no way back.
    if overlay::is_popup(window.label()) {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            // The panel is taken down through what keeps it in step with
            // its cards, or the next card would never bring it back.
            if window.label() == panel::window::LABEL {
                panel::window::closed(window.app_handle());
            } else {
                let _ = window.hide();
            }
        }
        return;
    }
    // An app in a window of its own is not the application either:
    // closing it saves and closes that window and nothing else.
    if windows::is_app_window(window.label()) {
        if matches!(event, WindowEvent::CloseRequested { .. }) {
            say_still_running(window.app_handle());
        }
        windows::on_window_event(window, event);
        return;
    }
    if let WindowEvent::Destroyed = event {
        for overlay::Popup { label, .. } in overlay::POPUPS {
            if let Some(popup) = window.app_handle().get_webview_window(label) {
                let _ = popup.destroy();
            }
        }
        // Asked to save and close on the way here; whatever has not
        // by now goes with the main window, or the process would
        // stay up behind a window of one app with no tray to quit
        // it from.
        windows::destroy_all(window.app_handle());
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        // Closing the window is not quitting. Quit is, from the tray
        // (or the platform's own quit), and it still saves and locks
        // on the way out.
        //
        // So the window hides and the process stays, with the vault
        // as it was: the seven o'clock brief happens whether or not
        // anybody opened anything, mail and reminders still arrive, a
        // vault served to another machine goes on being served, the
        // tray's quick actions still work, and an app open in a
        // window of its own (see `windows`) stays open. The window
        // comes back from the tray, the hotkey, a second launch or
        // the Dock.
        //
        // Which means an unlocked vault stays unlocked: its key, and
        // the search index, stay in memory behind a hidden window,
        // exactly as behind a window left open on a desk. The lock
        // timers go on running in it and decide when that ends, the
        // way they would there; Quit, or a lock, ends it at once.
        //
        // Hiding rather than destroying also keeps the webview, which
        // is what lets a notification raised at seven reach the
        // notification centre: the routing that decides banner or
        // toast lives in the interface, and a destroyed webview cannot
        // run it. See `events.rs`.
        // ...but only while the tray icon is up, because that is
        // where Quit is -- or while an app is open in a window of its
        // own, whose closing sees to the rest (`windows`) -- or,
        // failing both, while there is work here that needs no window
        // and the hotkey is a way back to it.
        //
        // The hotkey brings a hidden window back but cannot quit it,
        // and the window has no Quit of its own -- its close button is
        // this. So with the tray switched off, or on a desktop with no
        // StatusNotifier host to put it in, hiding an ordinary vault's
        // window would leave a process that can only be quit from the
        // command line, and closing the window is the last thing the
        // person can do to this application: it has to mean what it
        // says. A vault with a routine due, or being served, is the
        // exception it always was (see `AppState::stays_resident`):
        // stopping that is not what closing a window asks for. With
        // no tray, app window or hotkey, nothing hides.
        //
        // And never for the tray's Quit, which arrives here as this
        // same close request: hiding is what it is asking not to do.
        let handle = window.app_handle();
        let hides = window.try_state::<AppState>().is_some_and(|s| {
            windows::main_hides(
                s.is_quitting(),
                handle.state::<Tray>().is_showing(),
                windows::any_open(handle),
                hotkey::is_registered(handle) && s.stays_resident(),
            )
        });
        if hides {
            api.prevent_close();
            let _ = window.hide();
            return;
        }

        // Hold the window open for one round trip.
        //
        // The interface autosaves on a timer, so at the moment a
        // close arrives there is routinely a few hundred milliseconds
        // of typing that has not been written yet. Firing a flush and
        // letting the close proceed does not save it: the flush is an
        // async call across the IPC boundary, and it loses the race
        // against teardown essentially always. So the close is
        // cancelled, the interface is asked to finish its writes, and
        // it closes the window itself when they have landed.
        if let Some(state) = window.try_state::<AppState>()
            && state.begin_closing()
        {
            api.prevent_close();
            // Where everything is, before any of it goes.
            windows::keep::leaving(window.app_handle());
            // To this window alone: an app open in a window of its
            // own listens for the same event, and is asked on its
            // own just below.
            let _ = window.emit_to(window.label(), SAVE_AND_CLOSE, ());
            // The windows of one app go with this one, after
            // writing what was typed in them -- which
            // `ready_to_close` waits for before it locks.
            windows::close_all(window.app_handle());

            // ...but never at the cost of a window that will not
            // shut. A wedged or crashed interface never answers, and
            // quitting must not depend on it, so the close is made
            // unconditional shortly after. The delay is what a save
            // takes, generously: the writes are local.
            let window = window.clone();
            std::thread::spawn(move || {
                std::thread::sleep(CLOSE_GRACE);
                // Only a vault in this process: the one on another computer
                // keeps its own lock policy -- see `ready_to_close`.
                if let Some(state) = window.try_state::<AppState>()
                    && let Some(service) = state.local_service()
                    && let Some(vault) = service.get()
                {
                    tauri::async_runtime::block_on(jatayu_service::activity::keep_before_lock(
                        &service, &vault,
                    ));
                    vault.lock();
                }
                let _ = window.destroy();
            });
            return;
        }

        // Lock on the way out so a process that is going never
        // lingers with a decrypted key in memory, and so the search
        // index -- which holds plaintext -- is dropped.
        if let Some(state) = window.try_state::<AppState>()
            && let Some(service) = state.local_service()
            && let Some(vault) = service.get()
        {
            tauri::async_runtime::block_on(jatayu_service::activity::keep_before_lock(
                &service, &vault,
            ));
            vault.lock();
        }
    }
}

/// The app's configuration, capabilities and interface, built into the
/// binary once and used by the app and by the panel's child process
/// (`panel::child`), which is this binary run again.
pub(crate) fn context() -> tauri::Context<tauri::Wry> {
    tauri::generate_context!()
}

/// Start the desktop shell.
pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin registered: a second launch has to be
        // turned away before it can build a window or open a vault.
        //
        // Without it, launching the app twice gave two windows on one vault,
        // each with its own in-memory copy of whatever was open, and the
        // second to autosave silently overwrote the first. The vault's own
        // write lock now catches that too -- the second process would open
        // read-only -- but a read-only second window is a confusing thing to
        // be handed when what you wanted was the window you already had. So
        // the second launch raises the first and exits.
        // What the second asked for is opened or raised here: see `launch`.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| launch::second(app, argv)))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // Every frame of every window. See `webview_locks`.
        .plugin(webview_locks::plugin())
        // Registered for the *webview's* sake. The shell never posts through
        // it -- see `events.rs` for why the routing decision lives on one
        // side of the bridge only.
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .manage(AppState::new())
        // Empty until the interface asks for a tray. Nothing is put in the
        // menu bar on a machine where the setting is off, and nothing is put
        // there before the interface knows what belongs in it -- a tray that
        // appears at launch holding only "Quit" is worse than one that
        // appears a moment later holding the actions.
        .manage(Tray::default())
        // Counts nothing until the interface says what to count -- off by
        // default, see `badge.rs`.
        .manage(Badge::default())
        // Which global keys are wanted and how they are claimed -- see
        // `hotkey` -- and writing help's popup, which one of them opens.
        .manage(hotkey::Hotkeys::default())
        .manage(writing::Writing::default())
        // Voice typing, which another of them starts -- see `voicetyping`.
        .manage(voicetyping::VoiceTyping::default())
        // Apps opened in windows of their own, while they close -- see
        // `windows`.
        .manage(windows::AppWindows::default())
        // The lock over all of them, and the main window -- see `windowlock`.
        .manage(windowlock::WindowLock::default())
        // Offers to take notes, from the calendar or the microphone -- see
        // `offers` and `micwatch`.
        .manage(offers::Offers::default())
        // The panel in the corner of the screen -- see `panel`.
        .manage(panel::Panels::default())
        .manage(micwatch::MicWatch::default())
        // This machine's screen time -- see `screentime`.
        .manage(screentime::ScreenTime::default())
        // The newest release, and an update under way -- see `updates`.
        .manage(updates::Updates::default())
        // Where the windows were, and which apps had one. See
        // `windows::keep`.
        .manage(windows::keep::Keeper::default())
        // Where the player plays from, on Linux -- see `player`.
        .manage(player::Player::default())
        .setup(desktop_setup)
        // Registered here rather than on the icon, and once rather than per
        // icon: Tauri appends a menu handler given to `TrayIconBuilder` to a
        // process-wide list it never prunes, and dispatches every menu event
        // to all of them. See `tray::Tray::hide`.
        .on_menu_event(tray::on_menu_event)
        .on_tray_icon_event(tray::on_tray_icon_event)
        .register_asynchronous_uri_scheme_protocol("jatayu", |ctx, request, responder| {
            protocol::handle(ctx.app_handle(), request, responder);
        })
        .invoke_handler(tauri::generate_handler![
            // Deciding what this session is about. Not commands, because a
            // service is handed a vault rather than going to look for one.
            commands::bootstrap,
            commands::vault::create_vault,
            commands::vault::open_vault,
            // Bringing a vault back from a backup, and opening it here.
            commands::restore::look_at_backup,
            commands::restore::restore_backup,
            commands::restore::restore_progress,
            commands::restore::cancel_restore,
            commands::restore::switch_vault,
            commands::restore::other_vaults,
            // Everything else a vault can be asked to do.
            commands::call,
            // Looking at a vault on another computer.
            commands::list_remotes,
            commands::desktop::server::find_servers,
            commands::connect_remote,
            commands::connect_remote_login,
            commands::enroll_remote,
            commands::remote_can_recover,
            commands::recover_remote,
            commands::enable_remote_unlock,
            commands::disable_remote_unlock,
            commands::reconnect_remote,
            commands::disconnect_remote,
            commands::forget_remote,
            commands::set_lends_desk,
            // When the server restarts: how it reaches this person while their
            // vault is locked. The server answers these itself.
            commands::get_wake_contact,
            commands::set_wake_contact,
            commands::rotate_wake_topic,
            commands::test_wake_contact,
            // Administering a server holding several people's vaults: the
            // token stays in the keychain, the page asks by name.
            commands::desktop::server::admin_status,
            commands::desktop::server::set_admin_token,
            commands::desktop::server::clear_admin_token,
            commands::desktop::server::admin_call,
            // A sign-in whose code this computer catches on its own loopback
            // address, for a vault wherever it is. See `oauth_catch`.
            oauth_catch::oauth_catch_begin,
            oauth_catch::oauth_open,
            oauth_catch::oauth_catch_wait,
            oauth_catch::oauth_catch_cancel,
            // Serving this vault to other machines.
            commands::desktop::serving::share_status,
            commands::desktop::serving::share_start,
            commands::desktop::serving::share_stop,
            commands::desktop::serving::new_pairing_code,
            commands::desktop::serving::share_invite_desktop,
            commands::desktop::serving::cancel_pairing,
            commands::desktop::serving::revoke_device,
            commands::desktop::serving::set_remote_unlock,
            // Letting another program use this vault's tools over MCP.
            commands::desktop::serving::mcp_status,
            commands::desktop::serving::web_status,
            commands::desktop::serving::web_start,
            commands::desktop::serving::web_stop,
            commands::desktop::serving::mcp_start,
            commands::desktop::serving::mcp_stop,
            commands::desktop::serving::mcp_set_destructive,
            commands::desktop::serving::mcp_issue_token,
            // A notification the interface has decided should leave the
            // window. See `notice.rs` for why the plugin does not post it.
            notice::post_notification,
            // The picture on the system clipboard, for a paste WebKitGTK does
            // not hand the page. Raw bytes out, like `put_blob`'s raw bytes
            // in. See `clipboard.rs`.
            clipboard::clipboard_image,
            // The OS-wide key to the palette.
            commands::desktop::furniture::hotkey_status,
            commands::desktop::furniture::set_hotkey,
            commands::desktop::furniture::choose_shortcut,
            commands::desktop::furniture::record_shortcut,
            // Writing help over text selected in any application: its popup
            // and its setting. See `writing.rs`.
            writing::writing_selection,
            writing::writing_apply,
            writing::writing_dismiss,
            writing::writing_open_main,
            writing::writing_settings,
            writing::set_writing_settings,
            // Voice typing into whatever field has the keyboard: its setting.
            // What it shows is a card in the panel. See `voicetyping`.
            voicetyping::voice_typing_settings,
            voicetyping::set_voice_typing_settings,
            // Talking to the assistant from anywhere, with the talk key. See
            // `talk`.
            talk::talk_settings,
            talk::set_talk_settings,
            talk::talk_toggle,
            // What the assistant can do at this computer. See `desk`.
            desk::desk_abilities,
            // Where it may go about by name. See `going`.
            going::going_known,
            going::going_forget,
            // Calling the assistant by name instead of pressing the talk key.
            wake::wake_settings,
            wake::set_wake_settings,
            // Whether Jatayu starts when the person signs in. See `login`.
            login::start_at_login,
            login::set_start_at_login,
            // Where this computer's models run, and other programs using them.
            modelserver::model_place,
            modelserver::share_models,
            modelserver::new_models_key,
            modelserver::use_model_server,
            // What is taken out of the microphone before anything listens.
            microphone::microphone_settings,
            microphone::set_microphone_settings,
            microphone::microphone_model,
            // What this device hears and speaks with. See `device_speech`.
            device_speech::device_speech,
            device_speech::set_device_speech,
            device_speech::say_on_device,
            // The panel in the corner of the screen, and its page. See
            // `panel`.
            panel::panel_state,
            panel::panel_action,
            panel::panel_resize,
            panel::panel_focus,
            panel::panel_hold,
            panel::panel_drag,
            panel::panel_reset_place,
            panel::panel_theme,
            // The main window's half: the theme it shows, and the panel's
            // settings.
            panel::set_panel_theme,
            panel::settings::panel_settings,
            panel::settings::set_panel_settings,
            // The two that are not JSON in and JSON out: one takes a raw
            // body, the other answers with a stream. Reading bytes back is
            // neither -- that is the `jatayu://` handler in `protocol/mod.rs`.
            commands::put_blob,
            commands::send_message,
            // Giving files out, asked where with a save dialog: an export,
            // an attachment, a list the page wrote. See `handoff`.
            handoff::save_export,
            handoff::save_mail_part,
            handoff::save_text,
            handoff::save_blob,
            // A file picker and a folder picker. An archive read in never
            // touches the webview: see `transfer.rs`.
            transfer::open_import,
            transfer::pick_folder,
            // The files catalog's desktop half: pickers, opening a file in
            // another program, and saving copies. See `files.rs`.
            files::pick_and_import_files,
            files::import_paths,
            files::pick_files_folder,
            files::open_file_externally,
            files::reveal_file,
            handoff::export_files,
            // One chunk of a page-picked file upload: raw bytes, shared with
            // the phone shell. See `commands::upload_chunk`.
            commands::upload_chunk,
            // A plain copy of the connected server's files on this computer,
            // kept in step. Off until switched on. See `mirror`.
            mirror::commands::mirror_status,
            mirror::commands::mirror_save_settings,
            mirror::commands::mirror_pick_root,
            mirror::commands::mirror_sync_now,
            mirror::commands::mirror_confirm_held_back,
            mirror::commands::mirror_reveal,
            // Where the player plays a file from, on Linux -- see `player.rs`.
            player::media_address,
            // This process's own furniture.
            commands::desktop::vault::set_opens_itself,
            commands::desktop::vault::set_trusts_login,
            commands::desktop::furniture::ready_to_close,
            commands::desktop::furniture::set_tray_menu,
            commands::desktop::furniture::hide_tray,
            commands::desktop::furniture::set_tray_meeting,
            commands::desktop::furniture::set_badge,
            // An app in a window of its own, and that window handing what is
            // not its app back to the main one. See `windows.rs`.
            windows::open_app_window,
            windows::keep::reopen_app_windows,
            windows::show_in_main,
            // The main page saying it has started.
            windows::page_ready,
            // The lock over Jatayu's windows here. See `windowlock`.
            windowlock::lock_windows,
            windowlock::window_hidden,
            // Each app's own icon on this computer. See `appicons`.
            appicons::app_icons,
            appicons::set_app_icon,
            // Meeting notes: hearing a call. See `capture/` and
            // `meeting.rs`.
            meeting::meeting_start,
            meeting::meeting_stop,
            meeting::meeting_status,
            meeting::voice_enrol,
            // Talking to the assistant. See `voice`.
            voice::voice_start,
            voice::voice_stop,
            voice::voice_set_muted,
            voice::voice_set_screen,
            // Reading mail and articles aloud, and dictating. See `listen`
            // and `dictation`.
            listen::listen_start,
            listen::listen_pause,
            listen::listen_resume,
            listen::listen_skip,
            listen::listen_speed,
            listen::listen_stop,
            dictation::dictation_start,
            dictation::dictation_stop,
            dictation::dictation_cancel,
            // Meeting offers.
            offers::meeting_offer_answer,
            offers::meeting_offers,
            // New versions of the app. See `updates`.
            updates::update_status,
            updates::update_check,
            updates::set_update_settings,
            updates::update_install,
            // Screen time on this machine. See `screentime.rs`.
            screentime::screentime_status,
            screentime::screentime_set_tracking,
            screentime::screentime_set_device,
            screentime::screentime_install_gnome_extension,
            screentime::screentime_connect_browser,
            screentime::screentime_allow_titles,
            // The browser extension's folder. See `browserext`.
            browserext::browser_extension_folder,
            browserext::browser_extension_install,
            browserext::browser_extension_reveal,
            // Health: an Apple export. See `health.rs`.
            health::health_import_apple,
        ])
        .on_window_event(desktop_window_event)
        .build(context())
        .expect("failed to start Jatayu")
        .run(|app, event| {
            // Copies of another computer's files made to open here do not
            // outlast the app. See `remote::copies`.
            if matches!(event, tauri::RunEvent::Exit) {
                remote::copies::wipe_all();
                // Nor do the copies decrypted here to be read or listened to.
                if let Some(state) = app.try_state::<AppState>()
                    && let Some(service) = state.local_service()
                {
                    service.clear_working_copies();
                }
                updates::closed(app);
                // Audio that never reached the vault goes with the app.
                capture::say_unsent(app);
            }
            os::on_run_event(app, &event);
        });
}

/// Run before anything else starts, logging included. See `os`.
pub fn before_logging() {
    os::before_logging();
}
