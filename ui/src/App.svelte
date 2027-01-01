<script lang="ts">
  import { untrack } from 'svelte'
  import {
    api,
    isWeb,
    mobileShell,
    onMailLink,
    onNotificationOpened,
    onSaveAndClose,
  } from './lib/api'
  import { closesOnBack, details, phone } from './lib/phone/phone.svelte'
  import { inShell } from './lib/platform'
  // The stores, then the components, rather than the two interleaved.
  //
  // Importing a store is also what *constructs* it, and construction is what
  // registers its lock and flush hooks with `app`. So every app's store is
  // named here even when this file has nothing else to say to it -- those are
  // the side-effect imports below, and they are the reason a lock writes out a
  // half-typed note belonging to an app this component never mentions.
  //
  // App bar order first, then what every app shares, then the window's own.
  import { app } from './lib/state.svelte'
  import { APP_ORDER, APPS, hasSidebar } from './lib/apps'
  import { pinned } from './lib/shell/appwindow'
  import { followLinks, openLink } from './lib/shell/open-link'
  import './lib/notes/notes.svelte'
  import './lib/todo/todo.svelte'
  import { calendar } from './lib/calendar/calendar.svelte'
  import './lib/library/library.svelte'
  import './lib/mail/mail.svelte'
  import { actionPanes } from './lib/ui/action-pane.svelte'
  import './lib/feed/feed.svelte'
  import './lib/player/player.svelte'
  import './lib/feed/upnext.svelte'
  import { money } from './lib/money/money.svelte'
  import { screentime } from './lib/screentime/screentime.svelte'
  import { files } from './lib/files/files.svelte'
  import { health, type HealthQuestion } from './lib/health/health.svelte'
  import { practice } from './lib/practice/practice.svelte'
  import { phoneSync } from './lib/phone/phonesync.svelte'
  import { assistant } from './lib/assistant/assistant.svelte'
  import { proposals } from './lib/assistant/proposals.svelte'
  import { purpose } from './lib/goals/purpose.svelte'
  import { quick } from './lib/assistant/quick.svelte'
  import { reader } from './lib/reader/reader.svelte'
  import { tracking } from './lib/trackers/tracking.svelte'
  import { agent } from './lib/assistant/agent.svelte'
  import { live } from './lib/live.svelte'
  import { meetings } from './lib/meetings/meetings.svelte'
  import { menu } from './lib/ui/menu.svelte'
  import { notify } from './lib/ui/notify.svelte'
  import { help } from './lib/help/help.svelte'
  import { video } from './lib/help/video.svelte'
  import { panels } from './lib/ui/panels.svelte'
  import { shortcuts } from './lib/shell/shortcuts.svelte'
  import { sidebar } from './lib/shell/sidebar.svelte'
  import { drawer } from './lib/shell/drawer'
  import { windowSky } from './lib/shell/window-sky.svelte'
  import { tray } from './lib/shell/tray.svelte'
  import { updates } from './lib/shell/updates.svelte'
  import { badge } from './lib/shell/badge.svelte'
  // And the stores that only a view reaches. The views are loaded when first
  // shown (`lib/views.svelte.ts`); their stores are constructed here all the
  // same, for the reason above.
  import './lib/settings/backup.svelte'
  import './lib/connections/connections.svelte'
  import './lib/voice/dictation.svelte'
  import './lib/settings/transfer.svelte'
  import { hearWheelWhen } from './lib/ui/wheel'
  import { reloadForNewBuild, views, type ViewKey } from './lib/views.svelte'
  import { deps } from './lib/shell/screen.svelte'
  import AppBar from './components/shell/AppBar.svelte'
  import BottomBar from './components/shell/BottomBar.svelte'
  import Sidebar from './components/journal/Sidebar.svelte'
  // Each app's view, Settings and the shortcut sheet are not imported here:
  // they are loaded when first shown. See `lib/views.svelte.ts`.
  import LockScreen from './components/shell/LockScreen.svelte'
  import RecoveryCode from './components/shell/RecoveryCode.svelte'
  import Welcome from './components/onboarding/Welcome.svelte'
  import FirstRun from './components/onboarding/FirstRun.svelte'
  import ErrorScreen from './components/shell/ErrorScreen.svelte'
  import Logo from './components/ui/Logo.svelte'
  import Notices from './components/shell/Notices.svelte'
  import Toasts from './components/ui/Toasts.svelte'
  import Restore from './components/onboarding/Restore.svelte'
  import { restores } from './lib/settings/restore.svelte'
  import IncomingCall from './components/shell/IncomingCall.svelte'
  import { calls, startCallsAndNotifications } from './lib/phone/calls.svelte'
  import { push } from './lib/phone/push.svelte'
  import { phoneNotify } from './lib/phone/phone-notify.svelte'
  import { watchLockScreen } from './lib/phone/sitting-lock.svelte'
  import MailUndo from './components/mail/MailUndo.svelte'
  import ContextMenu from './components/ui/ContextMenu.svelte'
  import PictureView from './components/ui/PictureView.svelte'
  import Tooltips from './components/ui/Tooltips.svelte'
  import ChoiceDialog from './components/ui/ChoiceDialog.svelte'
  import ConfirmDialog from './components/ui/ConfirmDialog.svelte'
  import ProofDialog from './components/shell/ProofDialog.svelte'
  import Sheet from './components/ui/Sheet.svelte'
  import VersionGap from './components/shell/VersionGap.svelte'
  import ChatPanel from './components/assistant/ChatPanel.svelte'
  import Symbol from './components/ui/Symbol.svelte'
  import MeetingOfferBanner from './components/meetings/MeetingOfferBanner.svelte'
  import PhoneNotifyOffer from './components/shell/PhoneNotifyOffer.svelte'
  import PhoneStrip from './components/player/PhoneStrip.svelte'
  import MealHost from './components/health/MealHost.svelte'
  import PhoneWelcome from './components/onboarding/PhoneWelcome.svelte'
  import PlayerHost from './components/player/PlayerHost.svelte'
  import SessionHost from './components/sessions/SessionHost.svelte'
  import TopBar from './components/shell/TopBar.svelte'
  import HelpButton from './components/help/HelpButton.svelte'
  import WindowControls from './components/shell/WindowControls.svelte'

  void app.start()
  // The app it opens on, fetched while the vault is still being opened.
  // `start` has chosen it already: that part of it runs before its first
  // await.
  views.stage = app.section
  void views.ensure(app.section)
  // Let the Rust shell speak. Its background work -- refreshing subscribed
  // calendars on a timer -- previously had nowhere to report to but the log.
  //
  // The main window's alone, as are the tray, the badge, the assistant's rail
  // and meeting offers: one of each per process, and a window of one
  // app (`appwindow.ts`) posting every notification a second time is two of
  // it.
  if (!pinned) {
    notify.listenToShell((key) => {
      // Only on the computer it is about, not on a phone that is told too.
      if (!inShell || mobileShell) return undefined
      // A new version of the app: this is the page that installs it.
      if (key === 'app-version')
        return { label: 'See the update', run: () => panels.openSettings('general') }
      // An update to the browser extension asks for something new.
      if (key === 'browser-extension')
        return {
          label: 'See the extension',
          run: () => panels.openSettings('connections', 'browser'),
        }
      // This copy is too old for the computer it is connected to, which can
      // be heard on the lock screen, where there are no Settings to open.
      if (key === 'remote:outdated') return { label: 'Update…', run: () => (updates.needed = true) }
      return undefined
    })
  }
  // The web app on a phone: its service worker for notifications, and a
  // call or a conversation a tapped notification opened it on. The desktop
  // and phone apps hear calls through the shell's own events instead.
  if (!pinned && isWeb) startCallsAndNotifications(() => push.register())
  // The phone app: its notifications, and the one a tap opened it on.
  if (!pinned && mobileShell) phoneNotify.start()
  // The desktop app: a clicked notification opens what it is about. A window
  // of one app hears those about its app: the shell picks the window.
  if (inShell && !mobileShell) {
    onNotificationOpened((address) => calls.openAddress(address))
  }
  // A toast can be quoting an entry title or a project name, which are
  // decrypted contents of the vault. They go when the key does, for the same
  // reason the search index does.
  app.onLock(() => notify.clear())
  // And for the same reason: an open menu is quoting the row it was raised
  // on -- an entry title, a project name -- and those are vault contents.
  app.onLock(() => menu.close(false))
  // Settings is a page in the panes now rather than a dialog that used to
  // simply vanish with everything else behind the lock screen, so closing it
  // has to be said here -- otherwise `panels.settings` survives the lock
  // unchanged and whoever unlocks lands back in Settings instead of back in
  // whatever app they had open. See `panels.svelte.ts`'s own note.
  app.onLock(() => panels.closeSettings())
  // A peeking sidebar is drawn over whatever was open, and an unlock should
  // not find it still out.
  app.onLock(() => sidebar.hide())
  // A video is drawn over whatever screen is showing, the lock screen as well,
  // where it would go on talking on top of the password.
  app.onLock(() => video.close())

  // Notice writes that happened somewhere else. On a local vault that is this
  // window's own commands and it already knows; under server mode it is another
  // machine, and this is what keeps a list from going stale under somebody's
  // cursor.
  live.start()

  // The phone's lock screen follows the session under way.
  watchLockScreen()

  if (!pinned) {
    // Put the quick actions in the menu bar, and keep them in step with the
    // vault from here on. What is in it is a filtered view over the one
    // action table, so there is nothing for an app to register first.
    tray.start()

    // The number on the Dock or taskbar icon, if one has been chosen in
    // Settings. The shell counts it; this only tells the shell what to count.
    badge.start()

    // Whether the assistant's rail was showing is remembered across launches:
    // it is a panel somebody either works with or does not, and reopening it
    // every session is as wrong as closing it every session. What it holds is
    // loaded by the panel itself -- see `ensureLoaded`, which also covers the
    // rail still being open after a lock cleared everything behind it.
    // Not on a phone, where the assistant covers the screen: opening the
    // app should not open on a conversation because one was open last time.
    if (!phone.on) agent.restore()
  }

  // A phone's back button closes, in turn, whatever is over the app. See
  // `phone.svelte.ts`.
  closesOnBack(
    () => panels.settings !== null,
    () => panels.closeSettings(),
  )
  closesOnBack(
    () => phone.on && sidebar.peeking,
    () => sidebar.hide(),
  )
  closesOnBack(
    () => phone.on && agent.open && app.section !== 'assistant',
    () => void agent.toggle(),
  )
  // On a phone the assistant's panel covers the app it was opened over, so
  // choosing another app puts it away: it is about the app that was there.
  // (On a desktop it is a rail beside every app and stays.)
  let shownSection = app.section
  $effect(() => {
    const section = app.section
    if (section === shownSection) return
    shownSection = section
    if (phone.on && untrack(() => agent.open)) void agent.toggle()
  })

  // What the sidebar and the stage draw: the app chosen, once its view has
  // loaded, with the one being left kept on screen until then -- a moment at
  // most, see `views.follow`. The app bar and the title follow `app.section`
  // itself, at once.
  $effect.pre(() => {
    const section = app.section
    return untrack(() => views.follow(section))
  })
  const stage = $derived(views.stage)

  /**
   * On web access, reload to pick up the build the server now has; false
   * when this is not web access, or a reload has been tried for this build
   * already. See `reloadForNewBuild`.
   */
  function reloadStale(): boolean {
    return isWeb && reloadForNewBuild(() => app.flushAll())
  }

  /** What the button under a view that could not be loaded does. Asking for
   *  the same chunk again cannot help a page older than the build serving
   *  it, and a browser may answer from the failure it remembers anyway. */
  function retryView(key: ViewKey) {
    if (isWeb) void app.flushAll().then(() => location.reload())
    else views.retry(key)
  }

  // Unlocked: the page comes up under the fading sky (`data-landing`, app.css).
  let landing = $state(false)
  let locked = false
  $effect(() => {
    if (app.screen === 'locked') locked = true
    if (!locked || app.screen !== 'main') return
    locked = false
    landing = true
    const over = setTimeout(() => (landing = false), 900)
    return () => clearTimeout(over)
  })

  // A document being read, Settings and the shortcut sheet are loaded the
  // first time they are asked for, like the apps.
  $effect(() => {
    if (!reader.open) return
    void views.ensure('reader').then(() => {
      if (!reader.open || views.view('reader')) return
      // The reader could not be loaded. Its close buttons are in the part
      // that did not arrive, so it is closed here, or the app it was opened
      // from would stay hidden behind it until the vault locked.
      reader.close()
      if (reloadStale()) return
      notify.error(
        'Couldn’t open the reader',
        isWeb ? { action: { label: 'Reload', run: () => retryView('reader') } } : {},
      )
    })
  })
  // Activity stands where Settings does and is opened the same way, with
  // `panels.settings` naming it; it is a view of its own.
  const panelKey = $derived<ViewKey>(panels.settings === 'activity' ? 'activity' : 'settings')
  const panelName = $derived(panels.settings === 'activity' ? 'Activity' : 'Settings')
  $effect(() => {
    if (panels.settings !== null) void views.ensure(panelKey)
  })
  $effect(() => {
    if (panels.shortcuts) void views.ensure('shortcuts')
  })
  $effect(() => {
    if (help.open) void views.ensure('help')
  })
  $effect(() => {
    if (video.id) void views.ensure('video')
  })
  const viewKey = $derived<ViewKey>(reader.open && stage === reader.host ? 'reader' : stage)
  // Until the reader has loaded, the app it was opened from goes on showing
  // -- and if it cannot be, until the reader has been closed.
  const View = $derived(
    views.view(viewKey) ?? (viewKey === 'reader' ? views.view(stage) : undefined),
  )
  const Panel = $derived(panels.settings !== null ? views.view(panelKey) : undefined)
  const Shortcuts = $derived(panels.shortcuts ? views.view('shortcuts') : undefined)
  const Help = $derived(help.open ? views.view('help') : undefined)
  const Video = $derived(video.id ? views.view('video') : undefined)

  // A tab on web access can outlive the build that served it, and then
  // cannot load the apps it had not opened yet: it reloads, once, for what
  // is in front of somebody -- not for an app fetched ahead (`views.warm`).
  const unloaded = $derived(
    (!View && views.failed(viewKey)) ||
      (panels.settings !== null && views.failed(panelKey)) ||
      (panels.shortcuts && views.failed('shortcuts')) ||
      (help.open && views.failed('help')) ||
      (video.id !== null && views.failed('video')),
  )
  $effect(() => {
    if (unloaded) untrack(reloadStale)
  })

  // Once the first app has drawn, the ones used most lately are fetched in
  // the window's idle moments, so switching to them waits on nothing.
  $effect(() => {
    if (app.screen === 'main' && views.view(stage)) untrack(() => views.warm(stage))
  })

  // Something opened from an app's list, over it: back shows the list.
  closesOnBack(
    () => panels.settings === null && details.isOpen(app.section),
    () => details.close(app.section),
  )

  // Areas and goals, loaded once the vault is open and reloaded after every
  // unlock.
  //
  // Here rather than inside `state.svelte.ts`, which is where the unlock
  // itself happens: the purpose store reads `app`, so a store `app` also
  // read would be a cycle, and a cycle between two modules that both
  // construct singletons at import time is how a screen ends up blank with
  // one line in the console. This component already imports every store and
  // is where the app-level wiring belongs.
  //
  // Five unrelated places need these to draw a *name* — the picker, the
  // "File under" submenu on four different records, the todo list's
  // group-by, and every purpose chip — so loading on first use would show
  // up as a submenu that is empty the first time it is opened.
  $effect(() => {
    if (app.screen !== 'main') return
    void purpose.load()
    // The vault's trackers, and — on a vault written before they became
    // records — the one migration that cannot be a SQL step, since the old
    // definitions are inside a sealed journal payload no migration can read.
    void tracking.load()
    // Only the number, not the three lists behind it. The app bar draws it in
    // every app, so it must not cost a query per app; the Assistant app loads
    // the rest when it is opened.
    void assistant.refreshCount()
    // The other half of that same badge -- see `proposals.svelte.ts` and the
    // app bar, which adds the two together.
    void proposals.refreshCount()
    // Which quick asks are on. Every capture box in the application reads
    // this to decide whether to offer anything, so loading it on first use
    // would mean the first shelf, the first task and the first note of every
    // session silently got no suggestion.
    void quick.load()
    // The recording pill and the offer banner both need to hear from the
    // shell before either has anything to show; `capabilities.notes` is not
    // known until `app.status` has loaded, which is why this waits for
    // `main` rather than running at import time the way `live.start()` does.
    // A window of one app hears the recording too, not the offers: see
    // `start` itself.
    meetings.start()
    // The phone's own half, on the phone app alone (nothing anywhere else):
    // where its app usage, focus guard and health data stand, and the
    // listener that asks for a sync each time the app comes back to the
    // front. Installed once; asked again after each unlock, since a
    // permission may have been taken away in the system's settings meanwhile.
    void phoneSync.load()
  })

  // The apps that had a window of their own when the app last ran, where they
  // were. Once the vault is open, so that starting up is one lock screen, and
  // once: the shell ignores every ask but the first.
  $effect(() => {
    if (app.screen !== 'main' || pinned || !inShell || mobileShell) return
    const shown = untrack(() => APP_ORDER.filter((section) => app.canShow(section)))
    void api.reopenAppWindows(shown).catch(() => {})
  })

  // Each app tints the window with the accent of whatever it has selected:
  // the journal you are in, the project you are looking at, the shelf you are
  // browsing, or -- for the apps that span every one of those at once -- the
  // vault's own accent.
  //
  // `apps.ts`'s own `accent` per app, rather than a table kept here: that
  // used to be a chain of ternaries with a fallback on the end, which had
  // grown a clause per app and quietly gave any new one the *journal's*
  // accent, which is the one answer that is wrong everywhere.
  const accent = $derived(APPS[app.section].accent(deps))

  // Health's question is the one not already shaped for `ChoiceDialog`: it
  // has one yes and, sometimes, a second ("Delete with its results"), where
  // Money's and Screen time's carry their own `options` and `cancel`. Each
  // answer takes the question down before it runs, whatever the store does
  // after.
  function healthOptions(q: HealthQuestion) {
    const answer = (run: () => Promise<void>) => () => {
      health.question = null
      return run()
    }
    const options = [{ label: q.confirm, danger: true, run: answer(q.run) }]
    if (q.alternative) {
      options.push({ label: q.alternative.label, danger: true, run: answer(q.alternative.run) })
    }
    return options
  }

  // Each app's sidebar folds on its own -- see `sidebar.svelte.ts` -- and a
  // peek belongs to the app it was raised over, so changing app (or opening
  // Settings over it) puts one away.
  // Always, on a phone: there the sidebar is a drawer, out over the app when
  // the top bar's button opens it. See `Sidebar.svelte`.
  const folded = $derived(hasSidebar(stage) && (phone.on || sidebar.folded(stage)))
  $effect(() => {
    void app.section
    void panels.settings
    sidebar.hide()
  })

  // Whether the round assistant button is out, which is also what makes a
  // phone's floating bar leave room for it (`data-fab`, app.css). A phone's
  // only: a window has Ask at the end of its command field. Kept there even
  // with the Assistant in the bottom bar: the tab opens the Assistant app,
  // the button a conversation about what is on screen here, and that is the
  // one way to ask about it. Not over something opened from a list, whose
  // own bar has the width of the screen. Scrolling lists leave room for it
  // at their end (`--fab-clear`).
  const fabShown = $derived(
    phone.on &&
      !pinned &&
      app.screen === 'main' &&
      agent.supported &&
      !agent.open &&
      app.section !== 'assistant' &&
      actionPanes.count === 0 &&
      panels.settings === null,
  )
  $effect(() => {
    document.documentElement.toggleAttribute('data-fab', fabShown)
    return () => document.documentElement.removeAttribute('data-fab')
  })

  // What the window is called, for the task switcher and for telling the
  // windows of one app apart from the main one and from each other.
  // A window of one app keeps the name its icon has, whatever it shows.
  $effect(() => {
    const open = panels.settings !== null ? panelName : APPS[app.section].label
    document.title = pinned
      ? `Jatayu ${APPS[pinned].label}`
      : app.screen === 'main'
        ? `${open} · Jatayu`
        : 'Jatayu'
  })

  // A rough guess at the first-run wait: past a few seconds on the boot
  // screen, say what it is doing and offer another way out.
  let bootSlow = $state(false)
  $effect(() => {
    bootSlow = false
    if (app.screen !== 'loading') return
    const t = setTimeout(() => (bootSlow = true), 8000)
    return () => clearTimeout(t)
  })

  /**
   * The window's one keyboard handler.
   *
   * It used to be a switch over five modifier combinations here, and a
   * second `<svelte:window>` handler inside `CalendarView` for seven bare
   * letters. Both are now rows in `lib/shell/shortcuts.svelte.ts`, which is the
   * only place a shortcut is declared and the only thing that decides
   * whether one applies -- so a help sheet has somewhere to read from, and
   * two apps cannot quietly claim the same key.
   */
  function onKeydown(e: KeyboardEvent) {
    app.touch()
    shortcuts.press(e)
  }

  // An email address opens a new message here rather than another mail app,
  // whether the link was on the page or in a message's own frame.
  $effect(() => followLinks())
  onMailLink((url) => void openLink(url))

  /**
   * Write everything outstanding, then let the window close.
   *
   * The shell cancels the close and waits for this, because the old approach
   * -- firing the flushes from `beforeunload` and letting the close proceed
   * -- did not work. A flush is an async round trip to the backend and it
   * lost the race against teardown essentially every time, so up to
   * `AUTOSAVE_MS` of typing went with the window.
   *
   * Two attempts. The first failure is usually the transient kind -- a vault
   * that has just auto-locked, a database busy for a moment -- and the retry
   * costs milliseconds. If the second fails too the shell closes us on its
   * own timer regardless; the alternative is an app that refuses to quit.
   */
  onSaveAndClose(async () => {
    for (let attempt = 0; attempt < 2; attempt++) {
      await app.flushAll()
      if (!app.saveFailing) break
    }
    await api.readyToClose().catch(() => {})
  })

  // Still worth doing on a plain unload -- a dev reload, a webview the shell
  // did not close itself. It cannot be awaited here, so it is a second line
  // of defence behind the handshake above rather than the mechanism.
  function onBeforeUnload() {
    void app.flushAll()
  }

  // A phone puts a page away -- another app, the screen locked -- and may end
  // it there without a word: an iPhone never says `beforeunload`. So what is
  // outstanding, where the player and the reader are among it, is written
  // down as the page goes out of sight and as it is put away. Fired and
  // forgotten, as above; on web access those last reports go with
  // `keepalive` (`web.ts`), so they arrive however the page ends.
  function onPageHide() {
    void app.flushAll()
  }
  function onVisibilityChange() {
    if (document.visibilityState === 'hidden') void app.flushAll()
  }

  // A wheel is somebody being there too (see the window's listeners below),
  // but heard only once the screen timer is half gone: a wheel listener on
  // the window, even a passive one, makes the webview wait for this script
  // before it scrolls anything. See `lib/ui/wheel.ts`.
  $effect(() =>
    hearWheelWhen(
      () => app.wheelWanted(),
      () => app.touch(),
    ),
  )
</script>

<!-- The three that mean somebody is there. `touch` defers the screen lock and,
     on the machine holding the vault, the timer that forgets its key -- so
     every app has to be able to say so, not just the two with an editor in
     them. A press and a wheel cover the apps nobody types prose into:
     dragging a block, working the board, reading down a long entry. The
     wheel's is in the script above, since it cannot be on all the time. -->
<svelte:window
  onkeydown={onKeydown}
  onpointerdown={(e: PointerEvent) => {
    app.touch()
    shortcuts.pointerDown(e.target)
  }}
  onbeforeunload={onBeforeUnload}
  onpagehide={onPageHide}
/>
<svelte:document onvisibilitychange={onVisibilityChange} />

<!-- An app's view, or Settings, that could not be loaded. On web access that
     is most likely a page older than the build now serving it. -->
{#snippet unloadedView(label: string, key: ViewKey)}
  <div class="failed" role="alert">
    <p>Jatayu couldn’t show {label}. Try again.</p>
    {#if isWeb}
      <p>Jatayu may have been updated since this page was opened.</p>
    {/if}
    <button class="btn" onclick={() => retryView(key)}>
      {isWeb ? 'Reload the page' : 'Try again'}
    </button>
  </div>
{/snippet}

<!-- Outside the screen switch on purpose: a notification is a fact about
     the application, so it has to arrive on the lock screen and the error
     screen too. Those are the moments something has gone wrong. -->
<Toasts />
<!-- A call ringing the person's phone: over everything, as a phone's own
     call screen is. See `lib/phone/calls.svelte.ts`. -->
<IncomingCall />
<!-- Beside the toasts for the same reason: it is a fact about a message that
     is going out, which outlives leaving the Mail app. -->
<MailUndo />
<!-- Also outside the screen switch, and mounted once: there is one context
     menu in the window, and every list opens it through the store. -->
<ContextMenu />
<!-- And one picture looked at over the whole screen, whoever's it is. -->
<PictureView />
<!-- And one tooltip: every element says what it is, and this shows it. -->
<Tooltips />
<!-- The password, when a server asks for it again before a change that would
     outlast a paired desktop (see `lib/ui/proof.svelte.ts`). -->
<ProofDialog />
<!-- This copy is too old for the computer holding the vault: the update,
     over whatever is on screen. -->
{#if updates.needed}
  <Sheet title="Jatayu needs an update" onclose={() => (updates.needed = false)}>
    <VersionGap gap="here" />
  </Sheet>
{/if}
<!-- A restore from a backup, over the whole window. Here and not in Settings,
     which opens it: it can go on for longer than the window stays unlocked,
     and is here again afterwards. -->
{#if restores.shown && app.screen === 'main'}
  <Restore from={restores.shown.from} replacing onback={() => restores.close()} />
{/if}
<!-- The vault could not be copied before an update. Here because the button
     that starts one is in Settings and on the lock and error screens. -->
{#if updates.noBackup}
  <ConfirmDialog
    title="Update without a backup?"
    detail="{updates.noBackup} There will be no copy of your vault from before the update."
    confirmLabel="Update anyway"
    onconfirm={() => void updates.install(true)}
    oncancel={() => (updates.noBackup = null)}
  />
{/if}
<!-- A calendar event dragged somewhere that has to ask first: which of a
     series it means, or whether its guests are to be told. Here rather than
     in the calendar, because the server can answer after you have gone to
     another app, and a question nobody can see would leave the move waiting
     for ever. It names the event and the new time, so it reads anywhere. -->
{#if calendar.moveQuestion}
  {@const q = calendar.moveQuestion}
  <ChoiceDialog title={q.title} detail={q.detail} options={q.options} oncancel={q.cancel} />
{/if}
<!-- Money's "are you sure": disconnecting a bank, deleting an account, a
     category or transactions typed in. Asked by the store (`money.question`)
     rather than by whichever component pressed the button, so every way to
     the same act -- a menu, a key, the detail pane -- asks the same thing. It
     names what goes, so it reads anywhere. -->
{#if money.question}
  {@const q = money.question}
  <ChoiceDialog title={q.title} detail={q.detail} options={q.options} oncancel={q.cancel} />
{/if}

<!-- Practice's "are you sure": deleting a topic, which takes its cards and
     cases with it. Asked by the store (`practice.question`), as Money's is. -->
{#if practice.question}
  {@const q = practice.question}
  <ChoiceDialog title={q.title} detail={q.detail} options={q.options} oncancel={q.cancel} />
{/if}

<!-- Screen time's "are you sure": forgetting an app's or a site's history,
     deleting a category or a stretch of recorded time. Asked by the store
     (`screentime.question`), as Money's is. -->
{#if screentime.question}
  {@const q = screentime.question}
  <ChoiceDialog title={q.title} detail={q.detail} options={q.options} oncancel={q.cancel} />
{/if}

<!-- The Files app's: deleting for good, emptying the trash, forgetting files
     that went missing, deleting an album. Asked by the store
     (`files.question`), so every way to the same act -- a menu, a key, the
     inspector -- asks the same thing. Trashing does not ask: the trash is
     the undo. -->
{#if files.question}
  {@const q = files.question}
  <ChoiceDialog
    title={q.title}
    detail={q.body}
    options={[{ label: q.confirm, danger: q.danger, run: () => files.answer(true) }]}
    oncancel={() => files.answer(false)}
  />
{/if}

<!-- Health's "are you sure": forgetting a stretch of readings, deleting a
     medication, a condition, a meal or a document. Asked by the store
     (`health.question`), as Money's and Screen time's are, and naming what
     goes, so it reads anywhere. -->
{#if health.question}
  {@const q = health.question}
  <ChoiceDialog
    title={q.title}
    detail={q.body}
    options={healthOptions(q)}
    oncancel={() => (health.question = null)}
  />
{/if}

<div class="app" style="--journal-accent: {accent}">
  {#if app.screen !== 'main'}
    <!-- The window's title bar on the screens that have no top bar. Off
         macOS the window has none of its own, so without this strip the
         lock screen could be neither moved nor closed. -->
    <div
      class="titlebar"
      data-scene={windowSky.now ? 'sky' : undefined}
      data-sky={windowSky.now ?? undefined}
      data-tauri-drag-region
    >
      {#if app.screen !== 'loading'}<HelpButton />{/if}
      <WindowControls />
    </div>
  {/if}
  {#if app.screen === 'loading'}
    <div class="boot" role="status">
      <div class="mark"><Logo size={40} tile /></div>
      <p class="boot-text">
        {app.remote ? `Connecting to ${app.remote.name}…` : 'Opening your vault…'}
      </p>
      {#if bootSlow}
        <!-- A fresh start, not a second `start()` beside the one still
             waiting: two bootstraps racing would let the slower one move
             the screen after the person had chosen where to go. -->
        <div class="boot-slow">
          <p>This is taking longer than usual.</p>
          <div class="boot-actions">
            <button class="btn" onclick={() => location.reload()}>Try again</button>
          </div>
        </div>
      {/if}
    </div>
  {:else if app.screen === 'error'}
    <ErrorScreen />
  {:else if app.screen === 'setup'}
    <Welcome />
  {:else if app.screen === 'onboarding'}
    <FirstRun />
  {:else if app.screen === 'locked'}
    <LockScreen />
  {:else if app.screen === 'recovery' && app.recovery}
    <RecoveryCode
      code={app.recovery.code}
      onDone={() => app.finishRecovery()}
      onWithout={app.recovery.without ? () => app.declineRecovery() : null}
    />
  {:else}
    <!-- Above the panes, not inside one: a conflict or a read-only vault is
         a fact about the whole window, and it must be visible whichever app
         is open. -->
    <div class="shell" data-landing={landing || undefined} use:drawer>
      <!-- First, above the notices: it is the window's title bar as well as
           the bar that searches it: the window controls sit over its
           left end on macOS, and are drawn at its right end elsewhere. -->
      <TopBar />
      <Notices />
      {#if mobileShell}<PhoneNotifyOffer />{/if}
      <!-- A phone is offered nothing to record: see `meetings.canRecord`. -->
      {#if !pinned && !mobileShell && app.can('recordMeetings') && app.canShow('notes')}
        <MeetingOfferBanner />
      {/if}
      <div
        class="panes"
        class:pinned
        style:--app={panels.settings === null ? `var(--app-${stage})` : undefined}
      >
        <!-- A window of one app has nothing to switch between. A phone
             switches from the bar along the bottom, below. -->
        {#if !pinned && !phone.on}
          <AppBar />
        {/if}
        <!-- Settings, or Activity, stands in the place the current app's own sidebar and
             view would fill, not over them -- see `SettingsView.svelte`'s
             header comment for why it moved here. It draws its own
             sidebar-shaped nav of tabs, so none of the apps' is shown
             underneath, and `app.section` is left exactly as it was: closing
             Settings (the X, Escape, or choosing a different app) returns to
             whatever was open before. -->
        {#if Panel}
          <Panel />
        {:else if panels.settings !== null && views.failed(panelKey)}
          <div class="shell-stage">
            {@render unloadedView(panelName, panelKey)}
          </div>
        {:else}
          <!-- The Overview is one page and has no
               sidebar (`hasSidebar`). The Overview's half used to be the
               widget catalogue, a column spent on every visit on a list
               somebody reads when rearranging; that is the Add button's
               dialog now, and the page gets the width. -->
          {#if hasSidebar(stage)}
            <!-- Folded, the sidebar is out of the row and a strip along the
                 app's left edge stands in for it: resting the pointer there
                 draws it over the app for a quick choice. The fold button in
                 the strip above does the same. -->
            {#if folded && phone.on && sidebar.peeking}
              <!-- Behind a phone's drawer, over the bars too: a tap
                   outside it puts it away. -->
              <div class="scrim drawer" aria-hidden="true" onclick={() => sidebar.hide()}></div>
            {:else if folded && !phone.on}
              <div
                class="edge"
                aria-hidden="true"
                onpointerenter={(e) => {
                  if (e.pointerType === 'mouse') sidebar.reach()
                }}
                onpointerleave={() => sidebar.release()}
              ></div>
            {/if}
            <Sidebar {folded} />
          {/if}
          <!-- The open app, on the stage: one panel of the frame, the
               sidebar beside it another. See `.shell-stage` in app.css. -->
          <div class="shell-stage">
            <!-- A document being read stands in the place of the open app's
                 view: the sidebar and the assistant's rail stay either side
                 of it. -->
            <!-- One view failing to draw is that view's trouble, not the
                 window's: without this a single thrown error in a render
                 blanks the whole app with nothing to press. -->
            {#key stage}
              <svelte:boundary
                onerror={(e) => console.error(`${APPS[stage].label} failed to draw`, e)}
              >
                {#if View}
                  <View />
                {:else if views.failed(viewKey)}
                  {@render unloadedView(APPS[stage].label, viewKey)}
                {:else}
                  <!-- Its view has not loaded yet, past the moment the last
                       app was kept on screen for it. -->
                  <div class="stage-loading" aria-hidden="true"></div>
                {/if}
                {#snippet failed(_error, reset)}
                  <div class="failed" role="alert">
                    <p>Jatayu couldn’t show {APPS[stage].label}. Try again.</p>
                    <button class="btn" onclick={reset}>Try again</button>
                  </div>
                {/snippet}
              </svelte:boundary>
            {/key}
          </div>
        {/if}
        <!-- Last in the row, so it is the right-hand rail whichever app is
             open: the assistant works on every one of them. Except its own,
             where the conversation already has the whole window -- the rail
             there would be the same thread again, narrower. Whether it was
             open is kept, so leaving the Assistant app brings it back. -->
        {#if agent.open && agent.supported && app.section !== 'assistant'}
          <ChatPanel />
        {/if}

        <!-- The way in on a phone, at the side of its bar: about whatever is
             open. In a window it is Ask, in the top bar's field. Not over
             Settings: its corner is where a tab's Save is pinned (see
             `SettingsView.svelte`'s `.save` rule), and there is nothing
             selected on a settings page for it to ask about. -->
        {#if fabShown}
          <button
            class="float"
            onclick={() => void agent.toggle()}
            data-shortcut="assistant:open"
            aria-label="Open the assistant"
          >
            <!-- The assistant is Jatayu: its wing, filled, reads at this size where
                 the line drawing reads as a leaf. -->
            <Symbol name="wing" size={29} />
          </button>
        {/if}
      </div>
      {#if !pinned && phone.on && actionPanes.count === 0}
        <BottomBar />
      {/if}
      {#if !pinned && phone.on}<PhoneStrip />{/if}
    </div>

    <!-- The window's one media element, and the player's panel: outside the
         pane switch, so changing app never takes it down and what is playing
         goes on. Only here, once the vault is open -- what it plays is files
         from it -- and gone with the lock, which stops it. -->
    <PlayerHost />
    <!-- After the player's, so its pane is the one on top. -->
    <SessionHost />
    <!-- A meal is logged from any app, so its sheet is nobody's in particular. -->
    <MealHost />
    <!-- Once, on a phone that has just been joined to a vault on a computer. -->
    <PhoneWelcome />

    <!-- Over everything, and outside the pane switch: the shortcut sheet is
         the window's, not any one app's. Settings used to be drawn here
         too, the same way, when it was a dialog; it is one of the panes
         now, with `AppBar` beside it, so it is up inside `.panes` above. -->
    {#if Shortcuts}
      <Shortcuts />
    {/if}

    <!-- What has been pressed, while a sequence is half finished. Small, in
         the corner, and gone in a second: without it, `g` is a keystroke
         that appears to have done nothing. -->
    {#if shortcuts.pending.length > 0}
      <div class="chord" aria-hidden="true">
        {shortcuts.pending.join(' ').toUpperCase()} …
      </div>
    {/if}
  {/if}

  <!-- Help, over whatever screen is showing: the lock screen and the first
       run have a way to it too, and nothing in it comes from the vault. -->
  {#if Help}
    <Help />
  {/if}
  {#if Video}
    <Video />
  {/if}
</div>

<style>
  .app {
    height: 100%;
  }
  /* Over the screen rather than above it, so each screen keeps its whole
     height and centres its card in the window as before. Transparent: the
     screen's own background runs up to the window's edge. */
  .titlebar {
    position: fixed;
    top: var(--safe-top);
    left: 0;
    right: 0;
    z-index: 40;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    height: var(--topbar-h);
    padding-right: calc(var(--sp-2) + var(--safe-right));
  }
  /* A column, so a notice takes the height it needs and the panes take the
     rest -- rather than the notice overlaying the interface or pushing it
     off the bottom of the window. */
  .shell {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  /* What the page fades out into under a phone's floating bar (`.barfade`,
     app.css): the colour of a list, or of a page of cards. */
  :global([data-phone]) .shell:has(:global(.card-page)) {
    --fade: var(--bg);
  }

  /* The frame's panels in a row: the app bar, the sidebar, the stage the
     open app stands on (`.shell-stage` in app.css, `--surface` -- a step lighter
     than the sidebar and the app bar, which are the margin around the page,
     not more page), and the assistant's rail. No background of its own: the
     window's backdrop shows between the panels when a theme sets them apart
     by `--shell-gap`, and is the frame's colour when it does not. The gap
     runs along the right and the bottom too; the app bar needs none on the
     left, and a window of one app, which has no app bar, takes it there. */
  .panes {
    position: relative;
    display: flex;
    flex: 1;
    min-height: 0;
    gap: var(--shell-gap);
    padding: 0 var(--shell-gap) var(--shell-gap) 0;
    /* How far in from the window's edge the sidebar starts, for what is
       placed over the row rather than in it: the folded sidebar and the
       strip that brings it back. */
    --bar-w: var(--appbar-w);
  }
  .panes.pinned {
    padding-left: var(--shell-gap);
    --bar-w: 0px;
  }

  /* Where a folded sidebar is found again: a strip of the app's left edge,
     beside the app bar, a little wider than a pointer is likely to rest on
     by accident on its way somewhere else. Drawn under the sidebar it
     raises, so once that is out the pointer is over the sidebar itself. */
  .edge {
    position: absolute;
    top: 0;
    bottom: 0;
    left: calc(var(--bar-w) + var(--shell-gap));
    width: 10px;
    z-index: 35;
  }
  .scrim.drawer {
    z-index: 63;
  }
  .stage-loading {
    height: 100%;
    flex: 1;
  }

  /* At the side of a phone's floating bar, clear of the pages under it.
     `fixed` rather than absolute inside a pane: every one of the panes
     scrolls, and a button that scrolled away with the list would not be the
     standing offer it is meant to be. */
  .float {
    position: fixed;
    right: calc(var(--floatbar-in) + var(--safe-right));
    bottom: calc(
      var(--floatbar-in) + (var(--floatbar-h) - var(--floatbar-fab)) / 2 + var(--safe-bottom)
    );
    z-index: 62;
    display: grid;
    place-items: center;
    width: var(--floatbar-fab);
    height: var(--floatbar-fab);
    border-radius: 50%;
    /* The app's own mark, gold on midnight, in every theme: it is Jatayu,
       not one more filled button beside the screen's own. */
    background: var(--wing-night);
    color: var(--wing-gold);
    /* The back feathers nearly as bright as the front one: at a third of its
       strength they are mud on a dark disc. */
    --symbol-back: 0.7;
    box-shadow:
      inset 0 0 0 1px rgb(255 255 255 / 0.1),
      0 2px 8px rgb(18 22 40 / 0.18);
    transition: scale var(--fast) var(--ease);
  }
  /* With the keyboard up the room above it is for what is being typed, and
     the corner is where an editor's last line and its tools are. */
  :global(:root[data-keyboard]) .float {
    display: none;
  }
  .float:active {
    scale: 0.97;
  }

  /* At the top, under the strip: the bottom edge is where the toasts and
     the mail send-undo stand, and a pending key sequence lasts a second, so
     it must never sit on either. */
  .chord {
    position: fixed;
    left: 50%;
    top: calc(var(--topbar-h) + var(--sp-3));
    translate: -50% 0;
    z-index: 50;
    padding: var(--sp-2) var(--sp-4);
    border-radius: var(--radius-pill);
    background: var(--float);
    border: 1px solid var(--border);
    box-shadow: var(--shadow);
    font-size: var(--text-sm);
    font-weight: 500;
    letter-spacing: 0.08em;
    color: var(--fg-muted);
  }

  .boot {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    height: 100%;
    text-align: center;
  }
  .boot-text {
    margin: 0;
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .boot-slow {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--sp-3);
    font-size: var(--text-sm);
    color: var(--fg-muted);
  }
  .boot-slow p {
    margin: 0;
  }
  .boot-actions {
    display: flex;
    gap: var(--sp-2);
  }
  /* Where the open app was: said calmly, centred in the stage. */
  .failed {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: var(--sp-3);
    height: 100%;
    padding: var(--sp-6);
    text-align: center;
    color: var(--fg-muted);
  }
  .failed p {
    margin: 0;
  }
  .mark {
    animation: pulse 1.6s ease-in-out infinite;
  }
  @keyframes pulse {
    0%,
    100% {
      opacity: 0.3;
    }
    50% {
      opacity: 1;
    }
  }
</style>
