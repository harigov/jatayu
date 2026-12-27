package app.jatayu.phone

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.view.inputmethod.InputMethodManager
import androidx.activity.result.ActivityResult
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.health.connect.client.HealthConnectClient
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import app.tauri.PermissionState
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.InputStream
import java.lang.reflect.InvocationTargetException

/**
 * The phone's own half of Jatayu on Android, as a Tauri plugin: what
 * `crates/jatayu-phone/src/lib.rs` calls through `run_mobile_plugin`, each
 * command answering the camelCase JSON of the shapes there
 * (docs/plans/phone.md, "The plugin"):
 *
 * | command | does | answers |
 * |---|---|---|
 * | `status` | -- | `NativeStatus` |
 * | `request` | sends the person to the system's page or dialog for `kind` | `NativeStatus`, once back |
 * | `usageSince` | reads app usage since `sinceMs`, reaching back to `fromMs` ([UsageReader]) | `{runs, nowMs, openFromMs}` |
 * | `setGuard` | keeps the guard's orders, starts or stops [GuardService] | `NativeStatus` |
 * | `pickApps` | (iOS only) | rejected `unsupported` |
 * | `healthRead` | the next batch from Health Connect ([Health]) | `{batch, cursor, more}` |
 * | `healthCommit` | keeps a cursor | `{}` |
 * | `healthReset` | forgets where reading had got to | `{}` |
 * | `healthSeed` | debug builds: writes a day of sample records | `{inserted}` |
 * | `speechStatus` | whether the phone can recognise and speak on its own | `{hearing, speaking}`, each `{available, reason}` |
 * | `speechVoices` | the voices that work offline ([Speech]) | `{voices: [{id, name, language, natural}]}` |
 * | `speechPrepare` | fetches the on-device recogniser's language pack if missing | `{}` |
 * | `speechHear` | recognises 16 kHz mono audio on the phone | `{segments: [{startMs, endMs, text}]}` |
 * | `speechSay` | speaks text into samples | `{pcm, sampleRate}` |
 * | `audioHold` | says what the app does with sound (`microphone`, `speaker`), so [AudioService] keeps it going with the screen off | `{started}` |
 * | `liveVoice` | shows the conversation's state (`{live: {phase, muted, sinceMs} \| null}`) in [AudioService]'s notification, a Live Update on Android 16 ([LiveVoice]) | `{}` |
 * | `watchLive` | sends each press on that notification's buttons (`{action: "mute" \| "end"}`) through a channel ([LiveVoiceReceiver]) | `{}` |
 * | `showSitting` | shows a session's cards (`{cards}`) as an ongoing notification ([Sittings]) | `{}` |
 * | `hideSitting` | takes it down | `{}` |
 * | `sittingPresses` | what was pressed on it and not yet acknowledged | `{presses}` |
 * | `sittingPressesDone` | forgets the presses (`{ops}`) | `{}` |
 * | `watchSitting` | says (`{}`) through a channel that a press was queued | `{}` |
 * | `lockStatus` | whether the phone can ask who holds it ([AppLock]) | `{method, reason}` |
 * | `lockAsk` | shows the system's prompt for `reason` | `{outcome, why}` |
 * | `lockWatch` | starts or stops noting time away and blanking the recent-apps picture, per `on` | `{}` |
 * | `lockAway` | milliseconds away since last asked, then forgotten | `{ms}` |
 * | `authSessionOpen` | shows an https page in a Custom Tab and keeps the app running ([AuthSession]) | `{opened}` |
 * | `authSessionClose` | stops that and brings the app back to the front | `{}` |
 * | `scanCode` | reads a QR code with Google's scanner ([CodeScanner]) | `{text}`, null if backed out |
 * | `contacts` | whether the contacts may be read | `{access}` |
 * | `contactsAllow` | the system's question, when it can still be asked | `{access}`, once back |
 * | `contactsRead` | every person in the contacts ([ContactsReader]) | `{contacts}` |
 * | `calendars` | the calendars on the phone ([CalendarsReader]) | `{access, calendars}` |
 * | `calendarsAllow` | the system's question, when it can still be asked | `{access, calendars}`, once back |
 * | `calendarEvents` | what is on one calendar between `fromMs` and `toMs` | `{events}` |
 * | `notifyStatus` | whether notifications are allowed | `{permission}` |
 * | `notifyAsk` | the system's question, or the app's notification settings | `{permission}`, once back |
 * | `postNotification` | shows or replaces one ([Notifications]) | `{}` |
 * | `clearNotifications` | takes some down | `{}` |
 * | `takeOpened` | the address of the last notification tapped, once | `{url}` |
 * | `watchOpened` | sends the address of each tap through a channel | `{}` |
 * | `registerPush` | the Firebase token, when this build has a Firebase project ([Push]) | `{token, topic, sandbox}`, else rejected `unsupported` |
 * | `pushKeys` | the key pair and secret pushes are sealed to, made once ([Push]) | `{p256dh, auth}` |
 * | `unregisterPush` | deletes the Firebase token | `{}` |
 * | `registerVoip` | (iOS only) | rejected `unsupported` |
 * | `watchCalls` | sends each Answer or Decline on a ringing call (`{action: "answer" \| "end", call}`) through a channel ([Ringer]) | `{}` |
 * | `takeCallAction` | the last of those nobody was watching for, once | `{action, call}` or null |
 * | `endCall` | stops a call ringing | `{}` |
 * | `drawPage` | draws a page as a PNG in a locked-down web view ([Pages]) | `{png, width, height, contentWidth, contentHeight}` |
 * | `printPage` | prints a page as a PDF the same way | `{pdf}` |
 * | `readPage` | opens a site out of sight, through the app's proxy, and reads it ([Reader]) | `{url, answer}`, or rejected `unsupported` |
 * | `vaultKeyStore`, `vaultKeyRecall`, `vaultKeyForget` | keep the vault's key under the Keystore ([VaultKey]) | `{}`, `{key}` (null if none), `{}` |
 * | `folderPick` | the system's folder picker, keeping the permission ([Folders]) | `{uri?, label?}`, empty if backed out |
 * | `folderPut`, `folderGet`, `folderList`, `folderDelete` | files in that folder | `{}`, `{data}` (null if none), `{names}`, `{}` |
 * | `shareFiles` | asks what to do with files from the cache's `share/` folder: share, open, or save to the phone ([Share]) | `{}` |
 * | `watchBackground` | sends what the background says (a pass, the app moving) through a channel ([Background]) | `{}` |
 * | `backgroundDone` | a background pass is over | `{}` |
 * | `backgroundSchedule` | asks for the next pass ([Background]) | `{}` |
 * | `backgroundBusy` | work to keep going behind the app, or ended | `{}` |
 * | `appForeground` | whether the app is in front | `{foreground}` |
 * | `scheduleNotifications` | the notifications to show at their times ([Alarms]) | `{}` |
 * | `showWords` | how much a scheduled notification shows ([Alarms]) | `{}` |
 * | `watchPlayer`, `playerLoad`, `playerArtwork`, `playerPlay`, `playerPause`, `playerSeek`, `playerSpeed`, `playerVolume`, `playerHasNext`, `playerSkipLengths`, `playerHold`, `playerUnload`, `playerBytes` | the phone's own audio player ([AudioPlayer], `jatayu-phone/src/player.rs`) | `{}` |
 *
 * No JavaScript calls it; the app shell does, from Rust. Commands arrive on
 * the main thread; anything slow (reading events, every Health Connect
 * call) goes to the plugin's own coroutine scope and answers from there.
 * The guard itself does not live here: it is a service that runs with or
 * without the app open, and this only hands it its orders.
 */
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notifications"),
    Permission(strings = [Manifest.permission.RECORD_AUDIO], alias = "microphone"),
    Permission(strings = [Manifest.permission.READ_CONTACTS], alias = "contacts"),
    Permission(strings = [Manifest.permission.READ_CALENDAR], alias = "calendar"),
  ],
)
class PhonePlugin(private val activity: Activity) : Plugin(activity) {
  private val context: Context = activity.applicationContext
  private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
  private val usage = UsageReader(context)
  private val health = Health(context)
  private val addressBook = ContactsReader(context)
  private val calendarBook = CalendarsReader(context)
  private val speech = Speech(context, scope)
  private val appLock = AppLock(activity)
  private val authSession = AuthSession(activity)
  private val codeScanner = CodeScanner(activity)
  private val pages = Pages(activity)
  private val reader = Reader(activity)
  private val folders = Folders(context)
  private val share = Share(activity)
  private val notifications = Notifications(context).also {
    // A tap on a notification that started the app.
    it.heard(activity.intent)
  }

  /**
   * The app coming to the front and leaving it, as the whole process sees it
   * (any of the app's screens in front counts). Tauri 2.11 defines an
   * observer that would pass these on to a plugin's `onResume` and `onPause`
   * (`TauriLifecycleObserver`) but never registers it, so on Android those
   * are never called: the plugin watches for itself. Android tells an
   * observer added while the app is in front so at once. Leaving is said
   * 700 ms after the last screen goes, well inside the seconds Android still
   * lets an app that was just in front start a foreground service
   * ([Background.moved] may start one).
   */
  private val lifecycle = object : DefaultLifecycleObserver {
    override fun onResume(owner: LifecycleOwner) = cameToFront()

    override fun onPause(owner: LifecycleOwner) = Background.moved(context, false)
  }

  init {
    // The lifecycle takes observers on the main thread only.
    activity.runOnUiThread { ProcessLifecycleOwner.get().lifecycle.addObserver(lifecycle) }
  }

  /**
   * The app came to the front. If the guard should be running and is not
   * -- the app was force-stopped, which stops its services until it is
   * opened again -- this is the moment Android allows starting it.
   */
  private fun cameToFront() {
    if (!GuardService.running && GuardService.shouldRun(context)) GuardService.start(context)
    Background.moved(context, true)
  }

  /** A tap on a notification while the app runs. */
  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    notifications.heard(intent)
  }

  // ----- Status ----------------------------------------------------------------

  @Command
  fun status(invoke: Invoke) {
    answerStatus(invoke)
  }

  /**
   * Answer with `NativeStatus`, worked out off the main thread (whether
   * Health Connect granted any of the types read is a call to it). With
   * `guard`, first wait a moment for the guard's service to be running (or
   * stopped), since it starts and stops a little after being asked.
   */
  private fun answerStatus(invoke: Invoke, guard: Boolean? = null) {
    scope.launch {
      try {
        if (guard != null) {
          val until = System.currentTimeMillis() + GUARD_WAIT_MS
          while (GuardService.running != guard && System.currentTimeMillis() < until) delay(50)
        }
        invoke.resolve(statusJson())
      } catch (e: Exception) {
        invoke.reject("Could not tell what this phone allows: ${describe(e)}")
      }
    }
  }

  /**
   * `NativeStatus`. `guardMissing` names battery last when the app is not
   * left out of battery optimisation: optional (the shell never counts it
   * against `permitted`, nor asks for it when the guard is turned on), but
   * the settings page offers it, since without it Android may stop the
   * guard and, from Android 12, not let it start again in the background.
   * Health Connect's own trouble goes in `healthNote`, not `note`, so that
   * it is shown with Health and not over Screen time.
   */
  private suspend fun statusJson(): JSObject {
    val usagePermitted = usage.hasAccess()
    val missing = JSArray()
    if (!usagePermitted) missing.put(USAGE_ACCESS)
    if (!Settings.canDrawOverlays(context)) missing.put(OVERLAY)
    if (!notificationsAllowed()) missing.put(NOTIFICATIONS)
    if (!batteryExempt()) missing.put(BATTERY)
    val store = GuardStore(context)
    val sdk = health.sdkStatus()
    val healthAvailable = sdk == HealthConnectClient.SDK_AVAILABLE
    val out = JSObject()
      .put("platform", "android")
      .put("usageAvailable", true)
      .put("usagePermitted", usagePermitted)
      .put("guardAvailable", true)
      .put("guardMissing", missing)
      .put("guardRunning", GuardService.running)
      .put("guardLimits", if (store.enabled) store.enforced().size else 0)
      .put("picked", JSObject())
      .put("healthAvailable", healthAvailable)
      .put("healthPermitted", healthAvailable && health.permitted())
      .put("healthMedicationsAvailable", false)
      .put("healthMedicationsPermitted", false)
    health.note(sdk)?.let { out.put("healthNote", it) }
    return out
  }

  private fun notificationsAllowed(): Boolean = NotificationManagerCompat.from(context).areNotificationsEnabled()

  /** The app is left out of battery optimisation. */
  private fun batteryExempt(): Boolean {
    val power = context.getSystemService(Context.POWER_SERVICE) as PowerManager
    return power.isIgnoringBatteryOptimizations(context.packageName)
  }

  // ----- Asking for permissions -------------------------------------------------

  @Command
  fun request(invoke: Invoke) {
    when (val kind = args(invoke).getString("kind", "") ?: "") {
      USAGE_ACCESS -> openForResult(
        invoke,
        Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS, packageUri()),
        // The page for this app alone is there from Android 10.
        Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS),
      )
      OVERLAY -> openForResult(
        invoke,
        // From Android 11 this opens the list of apps whatever it is given.
        Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION, packageUri()),
        Intent(Settings.ACTION_MANAGE_OVERLAY_PERMISSION),
      )
      NOTIFICATIONS -> requestNotifications(invoke)
      BATTERY -> requestBattery(invoke)
      HEALTH -> requestHealth(invoke)
      FAMILY_CONTROLS -> invoke.reject("Screen Time authorisation is an iPhone's", UNSUPPORTED)
      else -> invoke.reject("Nothing to ask for under \"$kind\"")
    }
  }

  /**
   * Open a system page and answer with the status once the person is back.
   * `fallback` is tried when the phone has no such page (an older Android,
   * a maker that left it out); with neither, the status is answered now.
   */
  private fun openForResult(invoke: Invoke, intent: Intent, fallback: Intent?) {
    activity.runOnUiThread {
      try {
        startActivityForResult(invoke, intent, "returned")
      } catch (e: ActivityNotFoundException) {
        try {
          if (fallback != null) startActivityForResult(invoke, fallback, "returned") else answerStatus(invoke)
        } catch (e2: ActivityNotFoundException) {
          answerStatus(invoke)
        }
      }
    }
  }

  @ActivityCallback
  fun returned(invoke: Invoke, result: ActivityResult) {
    answerStatus(invoke)
  }

  /**
   * Android 13 and later ask; once the person has refused for good, or
   * before 13 when notifications were turned off by hand, the app's own
   * notification settings are the only way.
   */
  private fun requestNotifications(invoke: Invoke) {
    if (notificationsAllowed()) {
      answerStatus(invoke)
      return
    }
    val askable = Build.VERSION.SDK_INT >= 33 &&
      ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) !=
      PackageManager.PERMISSION_GRANTED &&
      getPermissionState(NOTIFICATIONS) != PermissionState.DENIED
    if (askable) {
      requestPermissionForAlias(NOTIFICATIONS, invoke, "notificationsAnswered")
    } else {
      openForResult(
        invoke,
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName),
        null,
      )
    }
  }

  @PermissionCallback
  fun notificationsAnswered(invoke: Invoke) {
    answerStatus(invoke)
  }

  private fun requestBattery(invoke: Invoke) {
    if (batteryExempt()) {
      answerStatus(invoke)
      return
    }
    openForResult(
      invoke,
      Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, packageUri()),
      Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
    )
  }

  /**
   * Health Connect's permission sheet when it is there; its Play Store page
   * when it needs installing or updating; otherwise just the status, whose
   * `healthNote` says why.
   */
  private fun requestHealth(invoke: Invoke) {
    when (health.sdkStatus()) {
      HealthConnectClient.SDK_AVAILABLE -> activity.runOnUiThread {
        try {
          startActivityForResult(invoke, health.requestIntent(), "returned")
        } catch (e: RuntimeException) {
          invoke.reject("Health Connect would not ask: ${describe(e)}")
        }
      }
      HealthConnectClient.SDK_UNAVAILABLE_PROVIDER_UPDATE_REQUIRED ->
        openForResult(invoke, health.storeIntent(), health.storeWebIntent())
      else -> answerStatus(invoke)
    }
  }

  private fun packageUri(): Uri = Uri.parse("package:" + context.packageName)

  // ----- App usage ---------------------------------------------------------------

  /**
   * The runs since `sinceMs`. Read from an hour before it, for a run already
   * going then, or from `fromMs` if that is earlier: what the last read
   * answered as `openFromMs`, when the earliest run still open at its `nowMs`
   * began, which the shell keeps beside its cursor. A run open at `sinceMs`
   * thus comes back whole however long it has lasted, as the contract says.
   */
  @Command
  fun usageSince(invoke: Invoke) {
    val args = args(invoke)
    val since = args.optLong("sinceMs", 0)
    val carried = if (args.isNull("fromMs")) null else args.optLong("fromMs", Long.MAX_VALUE)
    scope.launch {
      try {
        if (!usage.hasAccess()) {
          invoke.reject("Usage access is off for Jatayu: turn it on in Settings → Usage access")
          return@launch
        }
        val now = System.currentTimeMillis()
        val from = Usage.readFrom(minOf(since, now) - HOUR_MS, carried, now)
        val skip = usage.notCounted()
        val read = usage.read(from, now)
        val runs = JSONArray()
        for (run in read.runs) {
          if (run.end <= since || run.app in skip) continue
          runs.put(
            JSONObject()
              .put("app", run.app)
              .put("name", usage.label(run.app))
              .put("startMs", run.start)
              .put("endMs", run.end),
          )
        }
        val openFrom = read.openFrom { it !in skip }
        invoke.resolve(
          JSObject()
            .put("runs", runs)
            .put("nowMs", now)
            .put("openFromMs", openFrom ?: JSONObject.NULL),
        )
      } catch (e: Exception) {
        invoke.reject("Reading app usage failed: ${describe(e)}")
      }
    }
  }

  // ----- Contacts ----------------------------------------------------------------

  /** "denied" only when Android will not ask again; it has no "limited". */
  private fun contactsAccess(): String = when {
    ContextCompat.checkSelfPermission(context, Manifest.permission.READ_CONTACTS) ==
      PackageManager.PERMISSION_GRANTED -> "granted"
    getPermissionState(CONTACTS) == PermissionState.DENIED -> "denied"
    else -> "ask"
  }

  private fun contactsAnswer(invoke: Invoke) {
    invoke.resolve(JSObject().put("access", contactsAccess()))
  }

  @Command
  fun contacts(invoke: Invoke) {
    contactsAnswer(invoke)
  }

  @Command
  fun contactsAllow(invoke: Invoke) {
    if (contactsAccess() == "ask") requestPermissionForAlias(CONTACTS, invoke, "contactsAnswered")
    else contactsAnswer(invoke)
  }

  @PermissionCallback
  fun contactsAnswered(invoke: Invoke) {
    contactsAnswer(invoke)
  }

  @Command
  fun contactsRead(invoke: Invoke) {
    if (contactsAccess() != "granted") {
      invoke.reject("Jatayu isn’t allowed to read this phone’s contacts")
      return
    }
    scope.launch {
      try {
        invoke.resolve(JSObject().put("contacts", addressBook.read()))
      } catch (e: Exception) {
        invoke.reject("The phone’s contacts couldn’t be read: ${describe(e)}")
      }
    }
  }

  // ----- Calendars ----------------------------------------------------------------

  private fun calendarsAccess(): String = when {
    ContextCompat.checkSelfPermission(context, Manifest.permission.READ_CALENDAR) ==
      PackageManager.PERMISSION_GRANTED -> "granted"
    getPermissionState(CALENDAR) == PermissionState.DENIED -> "denied"
    else -> "ask"
  }

  private fun calendarsAnswer(invoke: Invoke) {
    val access = calendarsAccess()
    scope.launch {
      try {
        val calendars = if (access == "granted") calendarBook.list() else JSONArray()
        invoke.resolve(JSObject().put("access", access).put("calendars", calendars))
      } catch (e: Exception) {
        invoke.reject("The phone’s calendars couldn’t be read: ${describe(e)}")
      }
    }
  }

  @Command
  fun calendars(invoke: Invoke) {
    calendarsAnswer(invoke)
  }

  /** A refusal is not a failure: `access` says it. */
  @Command
  fun calendarsAllow(invoke: Invoke) {
    if (calendarsAccess() == "ask") requestPermissionForAlias(CALENDAR, invoke, "calendarsAnswered")
    else calendarsAnswer(invoke)
  }

  @PermissionCallback
  fun calendarsAnswered(invoke: Invoke) {
    calendarsAnswer(invoke)
  }

  /** Rejected, never empty, when the calendar cannot be read or is not here. */
  @Command
  fun calendarEvents(invoke: Invoke) {
    if (calendarsAccess() != "granted") {
      invoke.reject("Jatayu isn’t allowed to read this phone’s calendars")
      return
    }
    val args = args(invoke)
    val id = args.optString("id")
    val from = args.optLong("fromMs", 0)
    val to = args.optLong("toMs", 0)
    scope.launch {
      try {
        val events = calendarBook.events(id, from, to)
        if (events == null) invoke.reject("That calendar isn’t on this phone")
        else invoke.resolve(JSObject().put("events", events))
      } catch (e: Exception) {
        invoke.reject("The phone’s calendars couldn’t be read: ${describe(e)}")
      }
    }
  }

  // ----- The focus guard -----------------------------------------------------------

  /**
   * Keep the guard's orders and start or stop its service to match. The
   * limits are kept exactly as handed over (`SiteLimit[]`); the guard reads
   * what it needs from them each time.
   */
  @Command
  fun setGuard(invoke: Invoke) {
    val args = args(invoke)
    val enabled = args.optBoolean("enabled", false)
    val limits = args.optJSONArray("limits") ?: JSONArray()
    GuardStore(context).save(enabled, limits)
    val wanted = GuardService.shouldRun(context)
    if (wanted && !GuardService.running) {
      GuardService.start(context)
    } else if (!wanted && GuardService.running) {
      GuardService.stop(context)
    }
    // Already running and still wanted: it hears of the new limits through
    // the store's change listener.
    answerStatus(invoke, guard = wanted)
  }

  @Command
  fun pickApps(invoke: Invoke) {
    invoke.reject("On Android a limit names its apps itself", UNSUPPORTED)
  }

  // ----- Health Connect ----------------------------------------------------------

  @Command
  fun healthRead(invoke: Invoke) {
    scope.launch {
      try {
        invoke.resolve(JSObject.fromJSONObject(health.read()))
      } catch (e: HealthError) {
        invoke.reject(e.message, if (e.unsupported) UNSUPPORTED else null)
      } catch (e: SecurityException) {
        invoke.reject("Health Connect did not allow reading: ${describe(e)}")
      } catch (e: Exception) {
        invoke.reject("Reading Health Connect failed: ${describe(e)}")
      }
    }
  }

  @Command
  fun healthCommit(invoke: Invoke) {
    val cursor = args(invoke).getString("cursor", null)
    if (cursor.isNullOrEmpty()) {
      invoke.reject("There is no cursor to commit")
      return
    }
    scope.launch {
      try {
        health.commit(cursor)
        invoke.resolve(JSObject())
      } catch (e: Exception) {
        invoke.reject(describe(e))
      }
    }
  }

  @Command
  fun healthReset(invoke: Invoke) {
    scope.launch {
      try {
        health.reset()
        invoke.resolve(JSObject())
      } catch (e: Exception) {
        invoke.reject("Could not start health reading over: ${describe(e)}")
      }
    }
  }

  @Command
  fun healthResetKind(invoke: Invoke) {
    invoke.resolve(JSObject())
  }

  @Command
  fun healthBackground(invoke: Invoke) {
    invoke.resolve(JSObject())
  }

  /**
   * Debug builds: put a day of plausible records into Health Connect, so
   * that reading can be tried on an emulator, whose Health Connect starts
   * empty. Asks for the write permissions first if they are missing. The
   * seed lives only in the debug source set and is reached by name, so a
   * release build has neither it nor any permission to write; there this
   * answers `unsupported`.
   */
  @Command
  fun healthSeed(invoke: Invoke) {
    val seedClass = debugSeed()
    if (seedClass == null) {
      invoke.reject("Only a debug build can seed health data", UNSUPPORTED)
      return
    }
    val sdk = health.sdkStatus()
    if (sdk != HealthConnectClient.SDK_AVAILABLE) {
      invoke.reject(health.note(sdk) ?: "Health Connect is not available", UNSUPPORTED)
      return
    }
    scope.launch {
      try {
        val write = seedPermissions(seedClass)
        if (health.granted().containsAll(write)) {
          plant(invoke, seedClass)
        } else {
          activity.runOnUiThread {
            try {
              startActivityForResult(invoke, health.requestIntent(write), "seedPermitted")
            } catch (e: RuntimeException) {
              invoke.reject("Health Connect would not ask: ${describe(e)}")
            }
          }
        }
      } catch (e: Exception) {
        invoke.reject("Seeding Health Connect failed: ${describe(e)}")
      }
    }
  }

  @ActivityCallback
  fun seedPermitted(invoke: Invoke, result: ActivityResult) {
    val seedClass = debugSeed()
    if (seedClass == null) {
      invoke.reject("Only a debug build can seed health data", UNSUPPORTED)
      return
    }
    scope.launch {
      try {
        if (health.granted().containsAll(seedPermissions(seedClass))) {
          plant(invoke, seedClass)
        } else {
          invoke.reject("Health Connect did not allow writing the sample records")
        }
      } catch (e: Exception) {
        invoke.reject("Seeding Health Connect failed: ${describe(e)}")
      }
    }
  }

  private fun debugSeed(): Class<*>? = try {
    Class.forName(SEED_CLASS)
  } catch (e: ClassNotFoundException) {
    null
  }

  /** The permissions the seed writes with: `DebugSeed.permissions()`. */
  private fun seedPermissions(seedClass: Class<*>): Set<String> =
    (seedClass.getMethod("permissions").invoke(null) as? Set<*>)?.filterIsInstance<String>()?.toSet()
      ?: emptySet()

  /** Run `DebugSeed.seed(context)` and answer how many records it wrote. Blocks: call it off the main thread. */
  private fun plant(invoke: Invoke, seedClass: Class<*>) {
    val inserted = try {
      seedClass.getMethod("seed", Context::class.java).invoke(null, context) as? Int ?: 0
    } catch (e: InvocationTargetException) {
      throw (e.targetException as? Exception) ?: e
    }
    invoke.resolve(JSObject().put("inserted", inserted))
  }

  // ----- Speech on the phone itself ------------------------------------------------

  @Command
  fun speechStatus(invoke: Invoke) {
    scope.launch {
      try {
        invoke.resolve(
          JSObject()
            .put("hearing", availability(speech.hearingReason()))
            .put("speaking", availability(speech.speakingReason())),
        )
      } catch (e: Exception) {
        invoke.reject("Could not tell what speech this phone has: ${describe(e)}")
      }
    }
  }

  private fun availability(reason: String?): JSObject =
    JSObject().put("available", reason == null).put("reason", reason ?: JSONObject.NULL)

  @Command
  fun speechVoices(invoke: Invoke) {
    scope.launch {
      try {
        val voices = JSONArray()
        for (v in speech.voices()) {
          voices.put(
            JSONObject()
              .put("id", v.id)
              .put("name", v.name)
              .put("language", v.language)
              .put("natural", v.natural),
          )
        }
        invoke.resolve(JSObject().put("voices", voices))
      } catch (e: SpeechException) {
        invoke.reject(e.message, if (e.unsupported) UNSUPPORTED else null)
      } catch (e: Exception) {
        invoke.reject("Listing the phone's voices failed: ${describe(e)}")
      }
    }
  }

  @Command
  fun speechPrepare(invoke: Invoke) {
    val language = text(args(invoke), "language")
    scope.launch {
      try {
        if (Build.VERSION.SDK_INT < 33) throw SpeechException("Speech recognition on the phone itself needs Android 13", unsupported = true)
        speech.prepare(language)
        invoke.resolve(JSObject())
      } catch (e: SpeechException) {
        invoke.reject(e.message, if (e.unsupported) UNSUPPORTED else null)
      } catch (e: Exception) {
        invoke.reject("Getting the phone's recognizer ready failed: ${describe(e)}")
      }
    }
  }

  /** `pcm` is base64 of 16 kHz mono 16-bit little-endian samples. */
  @Command
  fun speechHear(invoke: Invoke) {
    val args = args(invoke)
    val pcm = text(args, "pcm")
    val language = text(args, "language")
    val expect = args.optJSONArray("expect")?.let { list ->
      (0 until list.length()).mapNotNull { list.optString(it, "").takeIf { w -> w.isNotBlank() } }
    } ?: emptyList()
    scope.launch {
      try {
        if (Build.VERSION.SDK_INT < 33) throw SpeechException("Speech recognition on the phone itself needs Android 13", unsupported = true)
        val samples = try {
          SpeechCodec.samplesOf(java.util.Base64.getDecoder().decode(pcm ?: ""))
        } catch (e: IllegalArgumentException) {
          throw SpeechException("The audio to hear was not 16-bit samples in base64")
        }
        val segments = JSONArray()
        for (seg in speech.hear(samples, language, expect)) {
          segments.put(JSONObject().put("startMs", seg.startMs).put("endMs", seg.endMs).put("text", seg.text))
        }
        invoke.resolve(JSObject().put("segments", segments))
      } catch (e: SpeechException) {
        invoke.reject(e.message, if (e.unsupported) UNSUPPORTED else null)
      } catch (e: Exception) {
        invoke.reject("Hearing on the phone failed: ${describe(e)}")
      }
    }
  }

  @Command
  fun speechSay(invoke: Invoke) {
    val args = args(invoke)
    val words = text(args, "text") ?: ""
    val voice = text(args, "voice")
    val speed = args.optDouble("speed", 1.0).toFloat()
    scope.launch {
      try {
        val (samples, rate) = speech.say(words, voice, speed)
        invoke.resolve(
          JSObject()
            .put("pcm", java.util.Base64.getEncoder().encodeToString(SpeechCodec.bytesOf(samples)))
            .put("sampleRate", rate),
        )
      } catch (e: SpeechException) {
        invoke.reject(e.message, if (e.unsupported) UNSUPPORTED else null)
      } catch (e: Exception) {
        invoke.reject("Speaking on the phone failed: ${describe(e)}")
      }
    }
  }

  // ----- Sound with the screen off ------------------------------------------------

  /**
   * What the app is doing with sound now, for [AudioService]: the microphone
   * (a conversation, a dictation), the speaker (a conversation, a reading),
   * neither to end it. Android refusing to start the service is not an
   * error: the app goes on without it, and says so in `started`.
   */
  @Command
  fun audioHold(invoke: Invoke) {
    val args = args(invoke)
    val started = AudioService.update(
      context,
      args.optBoolean("microphone", false),
      args.optBoolean("speaker", false),
    )
    invoke.resolve(JSObject().put("started", started))
  }

  // ----- A conversation shown live ---------------------------------------------------

  /**
   * Keeps the conversation's state and has [AudioService] show it, or --
   * given `null` -- show its plain notification again. If the service is not
   * running the state is only kept, and used when it next goes into the
   * foreground; `audioHold` alone decides whether it runs.
   */
  @Command
  fun liveVoice(invoke: Invoke) {
    val args = args(invoke)
    val live = if (args.isNull("live")) null else args.optJSONObject("live")
    LiveVoice.state = live?.let {
      LiveState(
        phase = it.optString("phase", ""),
        muted = it.optBoolean("muted", false),
        sinceMs = it.optLong("sinceMs", System.currentTimeMillis()),
      )
    }
    AudioService.refresh()
    invoke.resolve(JSObject())
  }

  @Command
  fun watchLive(invoke: Invoke) {
    try {
      LiveVoice.channel = invoke.parseArgs(WatchArgs::class.java).handler
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("Presses on the live conversation could not be watched: ${describe(e)}")
    }
  }

  // ----- Sign-in ----------------------------------------------------------------

  @Command
  fun authSessionOpen(invoke: Invoke) {
    val url = text(args(invoke), "url")
    invoke.resolve(JSObject().put("opened", url != null && authSession.open(url)))
  }

  @Command
  fun authSessionClose(invoke: Invoke) {
    authSession.close()
    invoke.resolve(JSObject())
  }

  /** Answers when the scanner has, from its listeners; this returns at once. */
  @Command
  fun scanCode(invoke: Invoke) {
    codeScanner.scan(invoke)
  }

  // ----- App lock ----------------------------------------------------------------

  @Command
  fun lockStatus(invoke: Invoke) {
    invoke.resolve(appLock.status())
  }

  /** Answers when the person has, from the prompt's callback; this returns at once. */
  @Command
  fun lockAsk(invoke: Invoke) {
    appLock.ask(text(args(invoke), "reason"), invoke)
  }

  @Command
  fun lockWatch(invoke: Invoke) {
    appLock.watch(args(invoke).optBoolean("on", false))
    invoke.resolve(JSObject())
  }

  @Command
  fun lockAway(invoke: Invoke) {
    invoke.resolve(JSObject().put("ms", appLock.takeAway()))
  }

  // ----- A session on the Lock Screen ---------------------------------------------

  @Command
  fun showSitting(invoke: Invoke) {
    val cards = args(invoke).optJSONObject("cards")
    if (cards == null) {
      invoke.reject("A session needs its cards")
      return
    }
    try {
      Sittings.show(context, cards)
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("The session could not be shown: ${describe(e)}")
    }
  }

  @Command
  fun hideSitting(invoke: Invoke) {
    Sittings.hide(context)
    invoke.resolve(JSObject())
  }

  @Command
  fun sittingPresses(invoke: Invoke) {
    invoke.resolve(JSObject().put("presses", Sittings.presses(context)))
  }

  @Command
  fun sittingPressesDone(invoke: Invoke) {
    val ops = args(invoke).optJSONArray("ops")
    Sittings.pressesDone(context, List(ops?.length() ?: 0) { ops?.optString(it, "") ?: "" }.toSet())
    invoke.resolve(JSObject())
  }

  @Command
  fun watchSitting(invoke: Invoke) {
    try {
      Sittings.channel = invoke.parseArgs(WatchArgs::class.java).handler
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("The session's buttons could not be watched: ${describe(e)}")
    }
  }

  // ----- Notifications -----------------------------------------------------------

  /**
   * Whether notifications may be shown. Android 13 and later ask; before it
   * they are on until turned off by hand, which only the settings page can
   * undo, so that is "denied" and never "ask".
   */
  private fun notifyPermission(): String = when {
    notificationsAllowed() -> "granted"
    Build.VERSION.SDK_INT >= 33 && getPermissionState(NOTIFICATIONS) != PermissionState.DENIED -> "ask"
    else -> "denied"
  }

  private fun notifyAnswer(invoke: Invoke) {
    invoke.resolve(JSObject().put("permission", notifyPermission()))
  }

  @Command
  fun notifyStatus(invoke: Invoke) {
    notifyAnswer(invoke)
  }

  /** The question when it can be asked, the app's notification settings when not. */
  @Command
  fun notifyAsk(invoke: Invoke) {
    when (notifyPermission()) {
      "granted" -> notifyAnswer(invoke)
      "ask" -> requestPermissionForAlias(NOTIFICATIONS, invoke, "notifyAnswered")
      else -> activity.runOnUiThread {
        val settings = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
          .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
        try {
          startActivityForResult(invoke, settings, "notifyReturned")
        } catch (e: ActivityNotFoundException) {
          notifyAnswer(invoke)
        }
      }
    }
  }

  @PermissionCallback
  fun notifyAnswered(invoke: Invoke) {
    notifyAnswer(invoke)
  }

  @ActivityCallback
  fun notifyReturned(invoke: Invoke, result: ActivityResult) {
    notifyAnswer(invoke)
  }

  @Command
  fun postNotification(invoke: Invoke) {
    val args = args(invoke)
    val id = text(args, "id")
    val title = text(args, "title")
    if (id == null || title == null) {
      invoke.reject("A notification needs an id and a title")
      return
    }
    try {
      notifications.post(id, title, text(args, "body"), text(args, "url"), args.optBoolean("quiet", false))
      invoke.resolve(JSObject())
    } catch (e: SecurityException) {
      invoke.reject("Notifications are turned off for Jatayu")
    } catch (e: Exception) {
      invoke.reject("The notification could not be shown: ${describe(e)}")
    }
  }

  @Command
  fun clearNotifications(invoke: Invoke) {
    val ids = args(invoke).optJSONArray("ids")
    notifications.clear(List(ids?.length() ?: 0) { ids?.optString(it, "") ?: "" })
    invoke.resolve(JSObject())
  }

  @Command
  fun takeOpened(invoke: Invoke) {
    invoke.resolve(Notifications.answer(notifications.take()))
  }

  @Command
  fun watchOpened(invoke: Invoke) {
    try {
      notifications.watch(invoke.parseArgs(WatchArgs::class.java).handler)
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("Taps on notifications could not be watched: ${describe(e)}")
    }
  }

  @Command
  fun registerPush(invoke: Invoke) {
    if (!Push.configured(context)) {
      invoke.reject("This build has no Firebase project", UNSUPPORTED)
      return
    }
    Push.token { token, failure ->
      if (token == null) {
        invoke.reject("The push token could not be had: ${failure?.let { describe(it) }}")
      } else {
        invoke.resolve(JSObject().put("token", token).put("topic", context.packageName).put("sandbox", false))
      }
    }
  }

  @Command
  fun pushKeys(invoke: Invoke) {
    try {
      val keys = Push.keys(context)
      invoke.resolve(JSObject().put("p256dh", keys.p256dh).put("auth", keys.authText))
    } catch (e: Exception) {
      invoke.reject("The push keys could not be made: ${describe(e)}")
    }
  }

  @Command
  fun unregisterPush(invoke: Invoke) {
    if (!Push.configured(context)) {
      invoke.resolve(JSObject())
      return
    }
    Push.deleteToken { failure ->
      if (failure == null) invoke.resolve(JSObject()) else invoke.reject("The push token could not be deleted: ${describe(failure)}")
    }
  }

  /** A VoIP push is Apple's: a ringing call here is a Firebase message ([Ringer]). */
  @Command
  fun registerVoip(invoke: Invoke) {
    invoke.reject("Android has no VoIP push", UNSUPPORTED)
  }

  @Command
  fun watchCalls(invoke: Invoke) {
    try {
      Ringer.watch(invoke.parseArgs(WatchArgs::class.java).handler)
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("Calls could not be watched: ${describe(e)}")
    }
  }

  @Command
  fun takeCallAction(invoke: Invoke) {
    val event = Ringer.take()
    if (event == null) invoke.resolve() else invoke.resolve(event)
  }

  @Command
  fun endCall(invoke: Invoke) {
    val call = text(args(invoke), "call")
    if (call != null) Ringer.cancel(context, call)
    invoke.resolve(JSObject())
  }

  // ----- Pages -----------------------------------------------------------------

  /** Answers when the page has been drawn, from [Pages]; this returns at once. */
  @Command
  fun drawPage(invoke: Invoke) {
    pages.draw(args(invoke)) { answer, error -> answerPage(invoke, answer, error) }
  }

  @Command
  fun printPage(invoke: Invoke) {
    pages.print(args(invoke)) { answer, error -> answerPage(invoke, answer, error) }
  }

  @Command
  fun readPage(invoke: Invoke) {
    reader.read(args(invoke)) { answer, error, unsupported ->
      if (answer != null) {
        invoke.resolve(answer)
      } else {
        invoke.reject(error ?: "The page could not be read", if (unsupported) UNSUPPORTED else null)
      }
    }
  }

  private fun answerPage(invoke: Invoke, answer: JSObject?, error: String?) {
    if (answer != null) invoke.resolve(answer) else invoke.reject(error ?: "The page could not be made")
  }

  // ----- The vault's key ---------------------------------------------------------

  @Command
  fun vaultKeyStore(invoke: Invoke) {
    val args = args(invoke)
    val name = text(args, "name")
    val key = args.optString("key", "")
    if (name == null || key.isEmpty()) {
      invoke.reject("A vault key needs a name and a key")
      return
    }
    try {
      VaultKey.store(context, name, key)
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("The vault key could not be kept: ${describe(e)}")
    }
  }

  @Command
  fun vaultKeyRecall(invoke: Invoke) {
    val name = text(args(invoke), "name")
    if (name == null) {
      invoke.reject("A vault key needs a name")
      return
    }
    try {
      invoke.resolve(JSObject().put("key", VaultKey.recall(context, name) ?: JSONObject.NULL))
    } catch (e: Exception) {
      invoke.reject("The vault key could not be read: ${describe(e)}")
    }
  }

  @Command
  fun vaultKeyForget(invoke: Invoke) {
    val name = text(args(invoke), "name")
    if (name == null) {
      invoke.reject("A vault key needs a name")
      return
    }
    scope.launch {
      try {
        VaultKey.forget(context, name)
        invoke.resolve(JSObject())
      } catch (e: Exception) {
        invoke.reject("The vault key could not be forgotten: ${describe(e)}")
      }
    }
  }

  // ----- A folder to back up to ----------------------------------------------------

  /** Answers when the person has chosen or backed out, from [folderPicked]; this returns at once. */
  @Command
  fun folderPick(invoke: Invoke) {
    val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(
      Intent.FLAG_GRANT_READ_URI_PERMISSION or
        Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
        Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
    )
    activity.runOnUiThread {
      try {
        startActivityForResult(invoke, intent, "folderPicked")
      } catch (e: ActivityNotFoundException) {
        invoke.reject("This phone has no folder picker")
      }
    }
  }

  @ActivityCallback
  fun folderPicked(invoke: Invoke, result: ActivityResult) {
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      invoke.resolve(JSObject())
      return
    }
    scope.launch {
      try {
        folders.keep(uri)
        invoke.resolve(JSObject().put("uri", uri.toString()).put("label", folders.label(uri)))
      } catch (e: Exception) {
        invoke.reject("That folder could not be kept: ${describe(e)}")
      }
    }
  }

  // ----- Files given out -----------------------------------------------------------

  /** Answers once the person has chosen what to do, or backed out. */
  @Command
  fun shareFiles(invoke: Invoke) {
    val args = args(invoke)
    val files = shared(args)
    if (files == null) {
      invoke.reject("Those files can’t be shared")
      return
    }
    activity.runOnUiThread {
      share.ask(
        files,
        open = args.optBoolean("open", false),
        send = { shareWork(invoke) { share.send(files) } },
        view = { shareWork(invoke) { share.view(files.first()) } },
        save = {
          try {
            startActivityForResult(
              invoke,
              share.saveIntent(files),
              if (files.size == 1) "sharedFileSaved" else "sharedFolderSaved",
            )
          } catch (e: ActivityNotFoundException) {
            invoke.reject("This phone has no file picker")
          }
        },
        cancel = {
          share.remove(files)
          invoke.resolve(JSObject())
        },
      )
    }
  }

  private fun shared(args: JSObject): List<File>? {
    val paths = args.optJSONArray("paths") ?: return null
    return share.files((0 until paths.length()).map { paths.optString(it) })
  }

  private fun shareWork(invoke: Invoke, block: () -> Unit) {
    try {
      block()
      invoke.resolve(JSObject())
    } catch (e: ActivityNotFoundException) {
      invoke.reject("No app on this phone opens this kind of file")
    } catch (e: Exception) {
      invoke.reject("The file could not be shared: ${describe(e)}")
    }
  }

  @ActivityCallback
  fun sharedFileSaved(invoke: Invoke, result: ActivityResult) {
    saveShared(invoke, result, share::saveTo)
  }

  @ActivityCallback
  fun sharedFolderSaved(invoke: Invoke, result: ActivityResult) {
    saveShared(invoke, result, share::saveInto)
  }

  /**
   * Copy the shared files to where the person picked, then remove them. They
   * are opened here, before the app is back in front: coming back may lock
   * the app, which removes what was written out, and an open file outlives
   * its name.
   */
  private fun saveShared(
    invoke: Invoke,
    result: ActivityResult,
    save: (Uri, List<Pair<String, InputStream>>) -> Unit,
  ) {
    val files = shared(args(invoke))
    val uri = result.data?.data
    if (result.resultCode != Activity.RESULT_OK || uri == null) {
      files?.let { share.remove(it) }
      invoke.resolve(JSObject())
      return
    }
    val open = try {
      files?.map { it.name to (it.inputStream() as InputStream) }
    } catch (e: Exception) {
      null
    }
    if (files == null || open == null) {
      invoke.reject("The file is no longer there to save. Try again.")
      return
    }
    scope.launch {
      try {
        save(uri, open)
        share.remove(files)
        activity.runOnUiThread { share.saved() }
        invoke.resolve(JSObject())
      } catch (e: Exception) {
        invoke.reject("The file could not be saved: ${describe(e)}")
      } finally {
        open.forEach { (_, input) -> input.close() }
      }
    }
  }

  @Command
  fun folderPut(invoke: Invoke) {
    val args = args(invoke)
    val uri = text(args, "uri")
    val name = text(args, "name")
    val data = args.optString("data", "")
    if (uri == null || name == null) {
      invoke.reject("A folder file needs a folder and a name")
      return
    }
    folderWork(invoke) {
      val bytes = try {
        android.util.Base64.decode(data, android.util.Base64.NO_WRAP)
      } catch (e: IllegalArgumentException) {
        throw FolderException("The data to keep was not base64")
      }
      folders.put(uri, name, bytes)
      JSObject()
    }
  }

  @Command
  fun folderGet(invoke: Invoke) {
    val args = args(invoke)
    val uri = text(args, "uri")
    val name = text(args, "name")
    if (uri == null || name == null) {
      invoke.reject("A folder file needs a folder and a name")
      return
    }
    folderWork(invoke) {
      val bytes = folders.get(uri, name)
      JSObject().put(
        "data",
        if (bytes == null) JSONObject.NULL else android.util.Base64.encodeToString(bytes, android.util.Base64.NO_WRAP),
      )
    }
  }

  @Command
  fun folderList(invoke: Invoke) {
    val args = args(invoke)
    val uri = text(args, "uri")
    if (uri == null) {
      invoke.reject("Listing a folder needs the folder")
      return
    }
    val prefix = args.optString("prefix", "")
    folderWork(invoke) {
      val names = JSONArray()
      val sizes = JSONArray()
      for ((name, size) in folders.list(uri, prefix)) {
        names.put(name)
        sizes.put(size ?: JSONObject.NULL)
      }
      JSObject().put("names", names).put("sizes", sizes)
    }
  }

  @Command
  fun folderDelete(invoke: Invoke) {
    val args = args(invoke)
    val uri = text(args, "uri")
    val name = text(args, "name")
    if (uri == null || name == null) {
      invoke.reject("A folder file needs a folder and a name")
      return
    }
    folderWork(invoke) {
      folders.delete(uri, name)
      JSObject()
    }
  }

  /** Run `work` on the IO scope and answer with what it returns, or why [Folders] could not reach the folder. */
  private fun folderWork(invoke: Invoke, work: () -> JSObject) {
    scope.launch {
      try {
        invoke.resolve(work())
      } catch (e: FolderException) {
        invoke.reject(e.message)
      } catch (e: Exception) {
        invoke.reject("Reaching the folder failed: ${describe(e)}")
      }
    }
  }

  // ----- Work behind the app ---------------------------------------------------------

  @Command
  fun watchBackground(invoke: Invoke) {
    try {
      Background.watch(invoke.parseArgs(WatchArgs::class.java).handler)
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("What the background says could not be watched: ${describe(e)}")
    }
  }

  @Command
  fun backgroundDone(invoke: Invoke) {
    val args = args(invoke)
    val id = text(args, "id")
    if (id == null) {
      invoke.reject("A background pass needs its id")
      return
    }
    Background.done(context, id, args.optBoolean("ok", false))
    invoke.resolve(JSObject())
  }

  @Command
  fun backgroundSchedule(invoke: Invoke) {
    val args = args(invoke)
    val at = if (args.isNull("at")) null else args.optLong("at")
    Background.schedule(context, at, args.optBoolean("overnight", false))
    invoke.resolve(JSObject())
  }

  @Command
  fun networkMetered(invoke: Invoke) {
    val network = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
    invoke.resolve(JSObject().put("metered", network.isActiveNetworkMetered))
  }

  @Command
  fun backgroundBusy(invoke: Invoke) {
    Background.busy(context, text(args(invoke), "label"))
    invoke.resolve(JSObject())
  }

  @Command
  fun backgroundCancel(invoke: Invoke) {
    invoke.resolve(JSObject())
  }

  @Command
  fun appForeground(invoke: Invoke) {
    invoke.resolve(
      JSObject()
        .put("foreground", Background.foreground)
        .put("protectedDataAvailable", true),
    )
  }

  @Command
  fun showWords(invoke: Invoke) {
    val args = args(invoke)
    Alarms.showWords(context, args.optJSONObject("hidden"), args.optBoolean("careful", false))
    invoke.resolve(JSObject())
  }

  @Command
  fun scheduleNotifications(invoke: Invoke) {
    try {
      Alarms.schedule(context, args(invoke).optJSONArray("items") ?: JSONArray())
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("The notifications could not be scheduled: ${describe(e)}")
    }
  }

  // ----- The audio player --------------------------------------------------------

  @Command
  fun watchPlayer(invoke: Invoke) = playerDo(invoke) {
    it.watch(invoke.parseArgs(WatchArgs::class.java).handler)
  }

  @Command
  fun playerLoad(invoke: Invoke) = playerDo(invoke) { it.load(args(invoke)) }

  @Command
  fun playerArtwork(invoke: Invoke) = playerDo(invoke) { it.artwork(args(invoke)) }

  @Command
  fun playerPlay(invoke: Invoke) = playerDo(invoke) { it.play() }

  @Command
  fun playerPause(invoke: Invoke) = playerDo(invoke) { it.pause() }

  @Command
  fun playerSeek(invoke: Invoke) = playerDo(invoke) { it.seek(args(invoke)) }

  @Command
  fun playerSpeed(invoke: Invoke) = playerDo(invoke) { it.speed(args(invoke)) }

  @Command
  fun playerVolume(invoke: Invoke) = playerDo(invoke) { it.volume(args(invoke)) }

  @Command
  fun playerHasNext(invoke: Invoke) = playerDo(invoke) { it.hasNext(args(invoke)) }

  @Command
  fun playerSkipLengths(invoke: Invoke) = playerDo(invoke) { it.skipLengths(args(invoke)) }

  @Command
  fun playerHold(invoke: Invoke) = playerDo(invoke) { it.hold(args(invoke)) }

  @Command
  fun playerUnload(invoke: Invoke) = playerDo(invoke) { it.unload() }

  @Command
  fun playerBytes(invoke: Invoke) = playerDo(invoke) { it.bytes(args(invoke)) }

  /** Do `work` on the player, here on the main thread, where it lives. */
  private fun playerDo(invoke: Invoke, work: (AudioPlayer) -> Unit) {
    try {
      work(AudioPlayer.of(context))
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("The audio player failed: ${describe(e)}")
    }
  }

  // ----- The custom keyboard -----------------------------------------------------

  @Command
  fun keyboardStore(invoke: Invoke) {
    val config = args(invoke).optJSONObject("config")
    if (config == null) {
      invoke.reject("The keyboard setup had no connection to keep")
      return
    }
    try {
      KeyboardStore.save(
        context,
        KeyboardConnection(
          host = config.optString("host", ""),
          fingerprint = config.optString("fingerprint", ""),
          name = config.optString("name", ""),
          user = config.optString("user", ""),
          token = config.optString("token", ""),
          deviceId = config.optString("deviceId", ""),
          connectionId = config.optString("connectionId", ""),
        ),
      )
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("The keyboard could not be set up: ${describe(e)}")
    }
  }

  @Command
  fun keyboardClear(invoke: Invoke) {
    KeyboardStore.clear(context)
    invoke.resolve(JSObject())
  }

  @Command
  fun keyboardConnection(invoke: Invoke) {
    val enabled = context.getSystemService(InputMethodManager::class.java)
      ?.enabledInputMethodList.orEmpty().any { it.packageName == context.packageName }
    invoke.resolve(
      JSObject()
        .put("connectionId", KeyboardStore.load(context)?.connectionId ?: "")
        .put("enabled", enabled)
        .put("microphone", microphonePermission()),
    )
  }

  private fun microphonePermission(): String = when {
    ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
      PackageManager.PERMISSION_GRANTED -> "granted"
    getPermissionState(MICROPHONE) == PermissionState.DENIED -> "denied"
    else -> "ask"
  }

  /** The keyboard records under the app's permission, and a keyboard has no
   *  activity to ask from. */
  @Command
  fun keyboardMicrophone(invoke: Invoke) {
    if (microphonePermission() == "ask") requestPermissionForAlias(MICROPHONE, invoke, "microphoneAnswered")
    else invoke.resolve(JSObject())
  }

  @PermissionCallback
  fun microphoneAnswered(invoke: Invoke) {
    invoke.resolve(JSObject())
  }

  /** This app's page in the system's settings, where a permission that was
   *  refused is allowed. */
  @Command
  fun openAppSettings(invoke: Invoke) {
    try {
      activity.startActivity(
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", activity.packageName, null)),
      )
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("Could not open the phone’s settings: ${describe(e)}")
    }
  }

  @Command
  fun keyboardOpenSettings(invoke: Invoke) {
    try {
      activity.startActivity(Intent(Settings.ACTION_INPUT_METHOD_SETTINGS))
      invoke.resolve(JSObject())
    } catch (e: Exception) {
      invoke.reject("Could not open the keyboard settings: ${describe(e)}")
    }
  }

  /** A text argument; none when absent, `null` or blank. */
  private fun text(args: JSObject, name: String): String? =
    if (args.isNull(name)) null else args.optString(name, "").takeIf { it.isNotBlank() }

  // ----- Helpers -------------------------------------------------------------------

  /**
   * The command's arguments. A command called with no payload gets the JSON
   * `null`, which is not an object; that reads as no arguments.
   */
  private fun args(invoke: Invoke): JSObject = try {
    invoke.getArgs()
  } catch (e: Exception) {
    JSObject()
  }

  private fun describe(e: Throwable): String = e.message?.ifBlank { null } ?: e.javaClass.simpleName

  companion object {
    /** The rejection code the shell turns into `Error::Unsupported`. */
    private const val UNSUPPORTED = "unsupported"

    // `Permission` names, as the shell sends and reads them. Notifications
    // is also the alias of an Android permission the plugin asks for
    // through Tauri (the class's annotation), as the microphone's is.
    private const val NOTIFICATIONS = "notifications"
    private const val MICROPHONE = "microphone"
    private const val CONTACTS = "contacts"
    private const val CALENDAR = "calendar"
    private const val USAGE_ACCESS = "usageAccess"
    private const val OVERLAY = "overlay"
    private const val BATTERY = "battery"
    private const val HEALTH = "health"
    private const val FAMILY_CONTROLS = "familyControls"

    private const val SEED_CLASS = "app.jatayu.phone.DebugSeed"
    private const val HOUR_MS = 60 * 60 * 1000L
    private const val GUARD_WAIT_MS = 1_500L
  }
}

/**
 * `watchOpened`'s, `watchLive`'s, `watchCalls`', `watchBackground`'s and
 * `watchPlayer`'s arguments: the Rust channel every tap, press, call event,
 * background event or word from the player is sent through. Read by
 * reflection, so `@InvokeArg` keeps it whole in a minified build; without it R8 renamed the class and dropped its
 * constructor, and every watch failed to start in a release build.
 */
@InvokeArg
class WatchArgs {
  lateinit var handler: Channel
}
