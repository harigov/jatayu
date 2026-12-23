package app.jatayu.phone

import android.content.ComponentName
import android.content.Context
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Base64
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingSimpleBasePlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.BaseDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSourceException
import androidx.media3.datasource.DataSpec
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.exoplayer.upstream.DefaultLoadErrorHandlingPolicy
import androidx.media3.extractor.DefaultExtractorsFactory
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import org.json.JSONObject
import java.io.IOException
import java.io.InterruptedIOException
import java.util.concurrent.CancellationException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicLong

/** What is loaded, as `playerLoad` described it (`PlayerLoad` in `player.rs`). */
class PlayerItem(
  val key: String,
  var skipBackMs: Long,
  var skipForwardMs: Long,
  var hasNext: Boolean,
) {
  /** `ended` is said once each time the end is reached. */
  var endedSaid = false
}

/**
 * The phone's own audio player: an [ExoPlayer] that plays one item, says
 * through the watcher what it is doing and is given its bytes by the shell
 * (`crates/jatayu-phone/src/player.rs`, docs/plans/native-player.md). One for
 * the process, so that it outlives the activity; [PlayerService] puts it on
 * the lock screen and keeps it going. Everything here is called on the main
 * thread except the reads, which come from ExoPlayer's loading thread.
 */
@OptIn(UnstableApi::class)
class AudioPlayer private constructor(private val app: Context) {
  private val main = Handler(Looper.getMainLooper())
  private val reads = PlayerReads()
  private var exo: ExoPlayer? = null
  private var system: SystemPlayer? = null

  /** Held so that [PlayerService] stays bound, and so is there to go into the foreground. */
  private var controller: ListenableFuture<MediaController>? = null

  /** The service while it exists. */
  var service: PlayerService? = null

  var item: PlayerItem? = null
    private set

  /** The microphone is somebody else's: nothing may start. */
  private var held = false

  /** When it came to rest, on the clock that runs while the phone sleeps. */
  private var restingSince: Long? = null

  private val tick = Runnable { sayState() }
  private val restedTooLong = Runnable { service?.review() }

  /** Whether it is meant to be making sound. */
  val playing: Boolean
    get() {
      val player = exo ?: return false
      return item != null &&
        player.playWhenReady &&
        player.playerError == null &&
        player.playbackState != Player.STATE_IDLE &&
        player.playbackState != Player.STATE_ENDED &&
        player.playbackSuppressionReason == Player.PLAYBACK_SUPPRESSION_REASON_NONE
    }

  /** Whether a press on a headset may start a stopped service: only with something to play. */
  fun canResume(): Boolean = item != null && !held

  /**
   * Whether the service should stay in the foreground though nothing sounds.
   * Media3 leaves it after ten minutes at most, and Android then freezes the
   * process, which is what a paused podcast must not have happen. Two hours
   * covers a long break without keeping a forgotten one for ever.
   */
  fun keepsForeground(): Boolean {
    val since = restingSince ?: return false
    return SystemClock.elapsedRealtime() - since < HOLD_PAUSED_MS
  }

  /** The player as the system's controls see it. */
  fun forSystem(): Player {
    system?.let { return it }
    val made = SystemPlayer(this, player())
    system = made
    return made
  }

  private fun player(): ExoPlayer {
    exo?.let { return it }
    val source = DataSource.Factory { PlayerDataSource(reads) }
    // Many podcasts are MP3s with no table to seek by.
    val extractors = DefaultExtractorsFactory().setConstantBitrateSeekingEnabled(true)
    val sources = DefaultMediaSourceFactory(source, extractors)
      // The connection to a computer may have to come back after the phone slept.
      .setLoadErrorHandlingPolicy(DefaultLoadErrorHandlingPolicy(LOAD_RETRIES))
    val speech = AudioAttributes.Builder()
      .setUsage(C.USAGE_MEDIA)
      .setContentType(C.AUDIO_CONTENT_TYPE_SPEECH)
      .build()
    val made = ExoPlayer.Builder(app)
      .setLooper(Looper.getMainLooper())
      .setMediaSourceFactory(sources)
      .setAudioAttributes(speech, true)
      .setHandleAudioBecomingNoisy(true)
      .setWakeMode(C.WAKE_MODE_NETWORK)
      .build()
    made.addListener(listener)
    exo = made
    return made
  }

  // ----- What the shell asks -------------------------------------------------

  fun watch(channel: Channel) {
    reads.channel = channel
  }

  fun load(args: JSONObject) {
    val key = args.getString("key")
    val file = args.getString("file")
    val next = PlayerItem(
      key,
      args.optLong("skipBackMs"),
      args.optLong("skipForwardMs"),
      args.optBoolean("hasNext", false),
    )
    val media = MediaItem.Builder()
      .setMediaId(key)
      .setUri(Uri.Builder().scheme("jatayu").authority("player").appendPath(file).build())
      .setMediaMetadata(
        MediaMetadata.Builder()
          .setTitle(args.optString("title"))
          .setArtist(args.optString("source"))
          .build(),
      )
      .build()
    val play = args.optBoolean("play", false) && !held
    val player = player()
    // Nothing is said while one item takes another's place: what the player
    // says meanwhile is about neither.
    item = null
    rest()
    if (!play) player.playWhenReady = false
    player.setPlaybackSpeed(speedOf(args))
    player.volume = volumeOf(args)
    player.setMediaItem(media, args.optLong("startMs").coerceAtLeast(0))
    player.prepare()
    player.playWhenReady = play
    item = next
    system?.refresh()
    service?.showButtons()
    connect()
    changed()
  }

  fun artwork(args: JSONObject) {
    val loaded = item ?: return
    if (args.optString("key") != loaded.key) return
    val player = exo ?: return
    val media = player.currentMediaItem ?: return
    val picture = Base64.decode(args.getString("data"), Base64.DEFAULT)
    val described = media.mediaMetadata.buildUpon()
      .setArtworkData(picture, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
      .build()
    // The address is the same, so the player takes the new words and picture
    // without reading the file again.
    player.replaceMediaItem(0, media.buildUpon().setMediaMetadata(described).build())
  }

  fun play() {
    if (item == null) return
    connect()
    start()
  }

  fun pause() {
    exo?.pause()
  }

  fun seek(args: JSONObject) {
    if (item == null) return
    exo?.seekTo(args.optLong("ms").coerceAtLeast(0))
  }

  fun speed(args: JSONObject) {
    exo?.setPlaybackSpeed(speedOf(args))
  }

  fun volume(args: JSONObject) {
    exo?.volume = volumeOf(args)
  }

  fun hasNext(args: JSONObject) {
    item?.hasNext = args.optBoolean("hasNext", false)
    system?.refresh()
    service?.showButtons()
  }

  fun skipLengths(args: JSONObject) {
    val loaded = item ?: return
    loaded.skipBackMs = args.optLong("backMs", loaded.skipBackMs)
    loaded.skipForwardMs = args.optLong("forwardMs", loaded.skipForwardMs)
    system?.refresh()
    service?.showButtons()
  }

  fun hold(args: JSONObject) {
    held = args.optBoolean("held", false)
    if (held) exo?.pause()
  }

  fun unload() {
    item = null
    rest()
    main.removeCallbacks(tick)
    exo?.run {
      playWhenReady = false
      stop()
      clearMediaItems()
    }
    letGo()
    service?.stopSelf()
  }

  /** The answer to a `read`. Only hands it over: it never waits for anything. */
  fun bytes(args: JSONObject) {
    val request = args.optLong("request", -1)
    var error = if (args.isNull("error")) null else args.optString("error")
    var data = ByteArray(0)
    if (error == null) {
      try {
        data = Base64.decode(args.optString("data"), Base64.DEFAULT)
      } catch (e: IllegalArgumentException) {
        error = "The piece of the file was garbled"
      }
    }
    reads.answer(request, PlayerPiece(args.optLong("total"), data, error))
  }

  // ----- The service -----------------------------------------------------------

  /**
   * Bind [PlayerService], which is what puts the player on the lock screen.
   * The player is told what to do directly, so a play asked for while this
   * connects is not lost: the service finds it playing and goes into the
   * foreground then.
   */
  private fun connect() {
    val there = controller
    if (there != null && (!there.isDone || connected(there))) return
    there?.let { MediaController.releaseFuture(it) }
    val token = SessionToken(app, ComponentName(app, PlayerService::class.java))
    controller = MediaController.Builder(app, token).buildAsync()
  }

  private fun connected(future: ListenableFuture<MediaController>): Boolean = try {
    Futures.getDone(future).isConnected
  } catch (e: ExecutionException) {
    false
  } catch (e: CancellationException) {
    false
  }

  /** Stop binding the service, so that it can end. */
  fun letGo() {
    controller?.let { MediaController.releaseFuture(it) }
    controller = null
  }

  // ----- What the system's controls ask ---------------------------------------

  /** Play, unless the microphone is somebody else's. */
  fun start() {
    val player = exo ?: return
    if (held || item == null) return
    // Idle with something loaded is after a failure: try once more, from
    // where it was.
    if (player.playbackState == Player.STATE_IDLE) player.prepare()
    if (player.playbackState == Player.STATE_ENDED) player.seekTo(0)
    player.play()
  }

  /** The system's controls are moving it. Said before the move, so it is known for what it is. */
  fun moved(fromMs: Long, toMs: Long) {
    val loaded = item ?: return
    reads.say(
      JSObject()
        .put("kind", "seeked")
        .put("key", loaded.key)
        .put("fromMs", fromMs.coerceAtLeast(0))
        .put("toMs", toMs.coerceAtLeast(0)),
    )
  }

  fun next() {
    val loaded = item ?: return
    if (loaded.hasNext) reads.say(JSObject().put("kind", "next").put("key", loaded.key))
  }

  // ----- What it says ----------------------------------------------------------

  private val listener = object : Player.Listener {
    override fun onEvents(player: Player, events: Player.Events) {
      if (item == null) return
      // Ahead of the pause that comes of it, which would otherwise look like
      // one somebody asked for.
      if (events.contains(Player.EVENT_PLAYER_ERROR)) sayFailure()
      if (events.containsAny(
          Player.EVENT_PLAYBACK_STATE_CHANGED,
          Player.EVENT_PLAY_WHEN_READY_CHANGED,
          Player.EVENT_PLAYBACK_SUPPRESSION_REASON_CHANGED,
          Player.EVENT_IS_PLAYING_CHANGED,
          Player.EVENT_TIMELINE_CHANGED,
          Player.EVENT_POSITION_DISCONTINUITY,
          Player.EVENT_PLAYER_ERROR,
        )
      ) {
        changed()
      }
    }
  }

  private fun changed() {
    val loaded = item ?: return
    val player = exo ?: return
    rest()
    sayState()
    if (player.playbackState != Player.STATE_ENDED) {
      loaded.endedSaid = false
    } else if (!loaded.endedSaid) {
      loaded.endedSaid = true
      reads.say(JSObject().put("kind", "ended").put("key", loaded.key))
      // Or a seek back from the end would start it by itself.
      player.pause()
    }
  }

  /** Note when it came to rest, or that it no longer is. */
  private fun rest() {
    val player = exo
    val resting = item != null && player != null && !playing && player.playbackState != Player.STATE_ENDED
    if (!resting) {
      restingSince = null
      main.removeCallbacks(restedTooLong)
    } else if (restingSince == null) {
      restingSince = SystemClock.elapsedRealtime()
      main.postDelayed(restedTooLong, HOLD_PAUSED_MS)
    }
  }

  private fun sayState() {
    main.removeCallbacks(tick)
    val loaded = item ?: return
    val player = exo ?: return
    val sounding = playing
    val state = JSObject()
      .put("kind", "state")
      .put("key", loaded.key)
      .put("positionMs", player.currentPosition.coerceAtLeast(0))
      .put("playing", sounding)
      .put("buffering", sounding && player.playbackState == Player.STATE_BUFFERING)
    if (player.duration != C.TIME_UNSET) state.put("durationMs", player.duration)
    reads.say(state)
    if (sounding) main.postDelayed(tick, TICK_MS)
  }

  private fun sayFailure() {
    val loaded = item ?: return
    val player = exo ?: return
    val error = player.playerError ?: return
    // Parsing (3000s) and decoding (4000s) are this phone not being able to
    // play the file. The audio output (5000s) failing is not the file's doing.
    val unsupported = error.errorCode in
      PlaybackException.ERROR_CODE_PARSING_CONTAINER_MALFORMED until
      PlaybackException.ERROR_CODE_AUDIO_TRACK_INIT_FAILED
    // Bytes that could not be had while it was paused are most likely the
    // connection gone to sleep: the next play tries again first.
    if (!unsupported && !player.playWhenReady) return
    reads.say(
      JSObject()
        .put("kind", "failed")
        .put("key", loaded.key)
        .put("reason", if (unsupported) "unsupported" else "read")
        .put("message", if (unsupported) "This phone cannot play this file" else "The file could not be read"),
    )
  }

  private fun speedOf(args: JSONObject): Float = args.optDouble("speed", 1.0).toFloat().coerceIn(0.1f, 8f)

  private fun volumeOf(args: JSONObject): Float = args.optDouble("volume", 1.0).toFloat().coerceIn(0f, 1f)

  companion object {
    private const val TICK_MS = 500L
    /** The shell tries each piece several times as well; a file that is gone should be said soon. */
    private const val LOAD_RETRIES = 4
    private const val HOLD_PAUSED_MS = 2 * 60 * 60 * 1000L

    /** The player, if anything has asked for one in this process. */
    @Volatile
    var current: AudioPlayer? = null
      private set

    fun of(context: Context): AudioPlayer = synchronized(this) {
      current ?: AudioPlayer(context.applicationContext).also { current = it }
    }
  }
}

/**
 * The player as the lock screen, the notification and a headset see it. It
 * holds one item, so Next is added here and passed on to the shell; what moves
 * it is reported as `seeked`; and while held it will not play.
 */
@OptIn(UnstableApi::class)
private class SystemPlayer(
  private val owner: AudioPlayer,
  private val inner: ExoPlayer,
) : ForwardingSimpleBasePlayer(inner) {
  /** What is offered has changed. */
  fun refresh() = invalidateState()

  override fun getState(): SimpleBasePlayer.State {
    val state = super.getState()
    val item = owner.item ?: return state
    val next = intArrayOf(Player.COMMAND_SEEK_TO_NEXT, Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
    val commands = state.availableCommands.buildUpon()
      // There is nothing before it; "previous" would only start it over.
      .removeAll(Player.COMMAND_SEEK_TO_PREVIOUS, Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
    if (item.hasNext) commands.addAll(*next) else commands.removeAll(*next)
    return state.buildUpon()
      .setAvailableCommands(commands.build())
      .setSeekBackIncrementMs(item.skipBackMs)
      .setSeekForwardIncrementMs(item.skipForwardMs)
      .build()
  }

  override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
    if (playWhenReady) owner.start() else inner.pause()
    return Futures.immediateVoidFuture()
  }

  // Stopping would leave the shell with a player that has nothing ready.
  override fun handleStop(): ListenableFuture<*> {
    inner.pause()
    return Futures.immediateVoidFuture()
  }

  override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int): ListenableFuture<*> {
    if (seekCommand == Player.COMMAND_SEEK_TO_NEXT || seekCommand == Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM) {
      owner.next()
    } else {
      val to = if (positionMs == C.TIME_UNSET) 0 else positionMs.coerceAtLeast(0)
      owner.moved(inner.currentPosition, to)
      inner.seekTo(to)
    }
    return Futures.immediateVoidFuture()
  }
}

/** A piece of the file, or why there is none. */
private class PlayerPiece(val total: Long, val data: ByteArray, val error: String?)

/** The way to the shell: events go out through it, and pieces of the file come back. */
private class PlayerReads {
  @Volatile
  var channel: Channel? = null

  private val last = AtomicLong()
  private val waiting = ConcurrentHashMap<Long, CompletableFuture<PlayerPiece>>()

  fun say(event: JSObject) {
    channel?.send(event)
  }

  /** Ask for bytes; the answer completes the future. */
  fun ask(file: String, start: Long, len: Long): Pair<Long, CompletableFuture<PlayerPiece>> {
    val target = channel ?: throw IOException("Nothing is there to read the file")
    val request = last.incrementAndGet()
    val answer = CompletableFuture<PlayerPiece>()
    waiting[request] = answer
    target.send(
      JSObject()
        .put("kind", "read")
        .put("request", request)
        .put("file", file)
        .put("start", start)
        .put("len", len),
    )
    return request to answer
  }

  fun answer(request: Long, piece: PlayerPiece) {
    waiting.remove(request)?.complete(piece)
  }

  fun forget(request: Long) {
    waiting.remove(request)
  }
}

/** A file read a piece at a time through the shell, on ExoPlayer's loading thread. */
@OptIn(UnstableApi::class)
private class PlayerDataSource(private val reads: PlayerReads) : BaseDataSource(true) {
  private var uri: Uri? = null
  private var file = ""
  private var position = 0L
  private var remaining = 0L
  private var piece = ByteArray(0)
  private var used = 0
  private var opened = false

  @Volatile
  private var pending: CompletableFuture<PlayerPiece>? = null

  override fun open(dataSpec: DataSpec): Long {
    uri = dataSpec.uri
    file = dataSpec.uri.lastPathSegment
      ?: throw DataSourceException(PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND)
    transferInitializing(dataSpec)
    position = dataSpec.position
    val bounded = dataSpec.length != C.LENGTH_UNSET.toLong()
    val first = fetch(if (bounded) minOf(dataSpec.length, MAX_READ) else MAX_READ)
    if (position >= first.total) {
      throw DataSourceException(PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE)
    }
    val left = first.total - position
    remaining = if (bounded) minOf(dataSpec.length, left) else left
    piece = first.data
    used = 0
    opened = true
    transferStarted(dataSpec)
    return remaining
  }

  override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
    if (length == 0) return 0
    if (remaining == 0L) return C.RESULT_END_OF_INPUT
    if (used >= piece.size) {
      piece = fetch(minOf(remaining, MAX_READ)).data
      used = 0
      if (piece.isEmpty()) throw IOException("The file ended before it should have")
    }
    val count = minOf(length.toLong(), (piece.size - used).toLong(), remaining).toInt()
    System.arraycopy(piece, used, buffer, offset, count)
    used += count
    position += count
    remaining -= count
    bytesTransferred(count)
    return count
  }

  override fun getUri(): Uri? = uri

  override fun close() {
    pending?.cancel(true)
    uri = null
    piece = ByteArray(0)
    if (opened) {
      opened = false
      transferEnded()
    }
  }

  /** Ask for `len` bytes where reading has got to, and wait. */
  private fun fetch(len: Long): PlayerPiece {
    val (request, answer) = reads.ask(file, position, len)
    pending = answer
    try {
      val piece = answer.get(READ_WAIT_S, TimeUnit.SECONDS)
      piece.error?.let { throw IOException(it) }
      return piece
    } catch (e: InterruptedException) {
      // The loader interrupts its thread to give a load up.
      Thread.currentThread().interrupt()
      throw InterruptedIOException()
    } catch (e: CancellationException) {
      throw InterruptedIOException()
    } catch (e: ExecutionException) {
      throw IOException(e)
    } catch (e: TimeoutException) {
      throw DataSourceException(e, PlaybackException.ERROR_CODE_IO_NETWORK_CONNECTION_TIMEOUT)
    } finally {
      pending = null
      reads.forget(request)
    }
  }

  private companion object {
    /** `MAX_READ` in `player.rs`. */
    const val MAX_READ = 512 * 1024L
    const val READ_WAIT_S = 30L
  }
}
