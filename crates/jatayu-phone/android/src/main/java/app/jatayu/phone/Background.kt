package app.jatayu.phone

import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.content.ContextCompat
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.workDataOf
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject
import java.util.Calendar
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

/**
 * What the phone's native half tells the Rust half about the app's own
 * life: in front or behind, and "do a pass now" when WorkManager wakes the
 * process. The messages go through the channel Rust opened with
 * `watchBackground`; the format is in `crates/jatayu-phone/src/background.rs`.
 *
 * Messages sent while no channel is kept (the runtime is not up yet) wait in
 * a short queue, the oldest dropped past [MAX_QUEUED], and are sent as soon
 * as [watch] hands a channel over.
 */
object Background {
  private const val TAG = "Jatayu"
  private const val MAX_QUEUED = 20
  private const val NEXT = "jatayu.next"
  private const val PERIODIC = "jatayu.periodic"
  private const val OVERNIGHT = "jatayu.overnight"
  private const val SOON = "jatayu.soon"

  /** Whether the app's activity is in front (set by [moved]). */
  @Volatile var foreground: Boolean = false

  @Volatile private var channel: Channel? = null
  private val lock = Any()
  private val queued = ArrayDeque<JSObject>()

  /** Passes waiting for Rust to say they are over, by id. */
  internal val passes = java.util.concurrent.ConcurrentHashMap<String, kotlinx.coroutines.CompletableDeferred<Boolean>>()

  /** Keep the Rust channel, and send what was said before it was there. */
  fun watch(channel: Channel) {
    val waiting: List<JSObject>
    synchronized(lock) {
      this.channel = channel
      waiting = queued.toList()
      queued.clear()
    }
    for (message in waiting) channel.send(message)
  }

  /**
   * What is running that would need to keep going were the app to leave the
   * front now, as Rust last said (`backgroundBusy`); null when nothing is.
   * Kept here so the service can be started the moment the app leaves, while
   * Android still counts it as in front, rather than after a round trip to
   * Rust, by which time it may refuse.
   */
  @Volatile private var pending: String? = null

  /** The app moved: true = to the front. */
  fun moved(context: Context, foreground: Boolean) {
    this.foreground = foreground
    if (foreground) {
      // Nothing needs keeping going while the person is looking.
      hold(context, null)
    } else {
      pending?.let { hold(context, it) }
    }
    send(JSObject().put("kind", if (foreground) "foreground" else "background"))
  }

  /** Whether the runtime has a channel to hear passes on. */
  internal fun watched(): Boolean = channel != null

  /** Tell Rust, or keep the message for when it listens. */
  internal fun send(message: JSObject) {
    val target: Channel?
    synchronized(lock) {
      target = channel
      if (target == null) {
        queued.addLast(message)
        while (queued.size > MAX_QUEUED) queued.removeFirst()
      }
    }
    target?.send(message)
  }

  /** The pass `id` is over. */
  fun done(context: Context, id: String, ok: Boolean) {
    passes[id]?.complete(ok)
  }

  /**
   * Ask WorkManager for the next pass at `atEpochSecs` (null = in 30
   * minutes, and never sooner than a minute away), with the 30-minute
   * periodic one as the net under it. With `overnight`, one longer pass at
   * 02:00, when the phone is charging.
   */
  fun schedule(context: Context, atEpochSecs: Long?, overnight: Boolean) {
    val manager = WorkManager.getInstance(context)
    val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
    val delay = if (atEpochSecs == null) {
      TimeUnit.MINUTES.toMillis(30)
    } else {
      maxOf(atEpochSecs * 1000 - System.currentTimeMillis(), TimeUnit.SECONDS.toMillis(60))
    }
    manager.enqueueUniqueWork(
      NEXT,
      ExistingWorkPolicy.REPLACE,
      OneTimeWorkRequestBuilder<BackgroundWorker>()
        .setInitialDelay(delay, TimeUnit.MILLISECONDS)
        .setConstraints(online)
        .setInputData(workDataOf("seconds" to 25))
        .build(),
    )
    manager.enqueueUniquePeriodicWork(
      PERIODIC,
      ExistingPeriodicWorkPolicy.KEEP,
      PeriodicWorkRequestBuilder<BackgroundWorker>(30, TimeUnit.MINUTES)
        .setConstraints(online)
        .setInputData(workDataOf("seconds" to 25))
        .build(),
    )
    if (overnight) {
      manager.enqueueUniqueWork(
        OVERNIGHT,
        ExistingWorkPolicy.KEEP,
        OneTimeWorkRequestBuilder<BackgroundWorker>()
          .setInitialDelay(untilTwoAm(), TimeUnit.MILLISECONDS)
          .setConstraints(
            Constraints.Builder()
              .setRequiredNetworkType(NetworkType.CONNECTED)
              .setRequiresCharging(true)
              .build(),
          )
          .setInputData(workDataOf("seconds" to 300))
          .build(),
      )
    }
  }

  /** A short pass as soon as there is a network, for something small that waits to be sent. */
  fun soon(context: Context) {
    val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()
    WorkManager.getInstance(context).enqueueUniqueWork(
      SOON,
      ExistingWorkPolicy.KEEP,
      OneTimeWorkRequestBuilder<BackgroundWorker>()
        .setConstraints(online)
        .setInputData(workDataOf("seconds" to 10))
        .build(),
    )
  }

  /** Milliseconds until the next 02:00 by the phone's clock. */
  private fun untilTwoAm(): Long {
    val now = Calendar.getInstance()
    val next = Calendar.getInstance().apply {
      set(Calendar.HOUR_OF_DAY, 2)
      set(Calendar.MINUTE, 0)
      set(Calendar.SECOND, 0)
      set(Calendar.MILLISECOND, 0)
      if (!after(now)) add(Calendar.DAY_OF_YEAR, 1)
    }
    return next.timeInMillis - now.timeInMillis
  }

  /**
   * What is running (`label`), or that nothing is. In front, it is only
   * remembered, for the moment the app leaves ([moved]); behind, the
   * service is started for it or stopped at once.
   */
  fun busy(context: Context, label: String?) {
    pending = label
    if (!foreground) hold(context, label)
  }

  /**
   * Work to keep going behind the app: a foreground service with a
   * notification naming `label`, or none when `label` is null. Android
   * refuses to start one when the app is not allowed to just now; that is
   * logged and the work goes on as the process lives.
   */
  private fun hold(context: Context, label: String?) {
    try {
      if (label != null) {
        ContextCompat.startForegroundService(
          context,
          Intent(context, BusyService::class.java).putExtra(BusyService.LABEL, label),
        )
      } else {
        context.stopService(Intent(context, BusyService::class.java))
      }
    } catch (e: IllegalStateException) {
      // ForegroundServiceStartNotAllowedException is one.
      Log.w(TAG, "background: Android would not start the service now", e)
    } catch (e: SecurityException) {
      Log.w(TAG, "background: Android would not start the service", e)
    }
  }
}
