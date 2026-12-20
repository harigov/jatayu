package app.jatayu.phone

import android.content.Context
import androidx.work.CoroutineWorker
import androidx.work.WorkerParameters
import app.tauri.plugin.JSObject
import java.util.UUID
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.withTimeoutOrNull

/**
 * One pass behind the app: WorkManager wakes the process, and this asks the
 * Rust half to do its sync for a few seconds, waiting until it says it is
 * over ([Background.done]) or the time is up.
 *
 * When no channel is kept, the app's runtime is not alive in this process
 * (Android started it only for this worker) and there is nobody to ask: the
 * pass ends at once. That is a known limit of this design, not a failure.
 */
class BackgroundWorker(context: Context, params: WorkerParameters) :
  CoroutineWorker(context, params) {

  override suspend fun doWork(): Result {
    if (!Background.watched()) return Result.success()
    val id = UUID.randomUUID().toString()
    val seconds = inputData.getInt("seconds", 25)
    val over = CompletableDeferred<Boolean>()
    Background.passes[id] = over
    try {
      Background.send(JSObject().put("kind", "pass").put("id", id).put("seconds", seconds))
      val finished = withTimeoutOrNull((seconds + 5) * 1000L) { over.await() }
      if (finished == null) expired(id)
    } catch (e: CancellationException) {
      // WorkManager stopped the pass: say so, then let it go.
      expired(id)
      throw e
    } finally {
      Background.passes.remove(id)
    }
    return Result.success()
  }

  private fun expired(id: String) {
    Background.send(JSObject().put("kind", "expired").put("id", id))
  }
}
