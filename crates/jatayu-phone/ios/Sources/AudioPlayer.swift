// The phone's own audio player, on an iPhone: a podcast or a recording played
// by `AVPlayer` and not by the page, so that it goes on with the phone locked
// and starts again from the AirPods or the lock screen after any pause. The
// contract is crates/jatayu-phone/src/player.rs, the design
// docs/plans/native-player.md.
//
// This only plays. It holds one item, does as it is told, answers the
// system's controls at once and by itself, and says what it is doing. What
// was heard and what plays next are the shell's.
//
// It is given no address to play from. The item's URL has a scheme of our
// own, so AVFoundation asks `PlayerLoader` for every piece of the file, and
// that asks the shell through the watcher's channel.
//
// `AudioPlayer` belongs to the main thread, every part of it. `PlayerLoader`
// belongs to its own serial queue, so that a piece of a file never waits on
// the main thread.

import AVFoundation
import Foundation
import MediaPlayer
import Tauri
import UIKit
import UniformTypeIdentifiers

/// `jatayu_phone::PlayerEvent`. What a kind does not have is left out.
struct PlayerEventOut: Encodable {
  let kind: String
  var key: String?
  var positionMs: Int64?
  var durationMs: Int64?
  var playing: Bool?
  var buffering: Bool?
  var fromMs: Int64?
  var toMs: Int64?
  var reason: String?
  var message: String?
  var request: UInt64?
  var file: String?
  var start: Int64?
  var len: Int64?
}

/// The channel of `watchPlayer`, which both the player and the loader send
/// through, each from its own thread.
final class PlayerEvents {
  static let shared = PlayerEvents()

  private let lock = NSLock()
  private var channel: Channel?

  func watch(_ channel: Channel) {
    lock.lock()
    self.channel = channel
    lock.unlock()
  }

  func send(_ event: PlayerEventOut) {
    lock.lock()
    let channel = self.channel
    lock.unlock()
    _ = try? channel?.send(event)
  }
}

// ---- the file's bytes ----------------------------------------------------------

/// Answers AVFoundation's requests for the file with pieces asked of the
/// shell: one piece at a time for each request.
final class PlayerLoader: NSObject, AVAssetResourceLoaderDelegate {
  static let shared = PlayerLoader()

  static let scheme = "jatayu-player"
  /// `jatayu_phone::MAX_READ`.
  private static let maxRead: Int64 = 512 * 1024
  /// How long a piece may take before it is given up.
  private static let patience: TimeInterval = 30

  let queue = DispatchQueue(label: "app.jatayu.phone.player.loader")

  private struct Read {
    let loading: AVAssetResourceLoadingRequest
    let key: String
    let file: String
    let timeout: DispatchWorkItem
  }

  /// The reads not yet answered, by their request number.
  private var reads: [UInt64: Read] = [:]
  private var lastRequest: UInt64 = 0
  /// Each file's length, once a piece of it has said.
  private var totals: [String: Int64] = [:]

  /// The item's address: the file, and the load it belongs to.
  static func url(file: String, key: String) -> URL? {
    var components = URLComponents()
    components.scheme = scheme
    components.host = "file"
    components.path = "/" + file
    components.queryItems = [URLQueryItem(name: "k", value: key)]
    return components.url
  }

  func resourceLoader(
    _ resourceLoader: AVAssetResourceLoader,
    shouldWaitForLoadingOfRequestedResource loadingRequest: AVAssetResourceLoadingRequest
  ) -> Bool {
    guard let url = loadingRequest.request.url, url.scheme == Self.scheme,
      let components = URLComponents(url: url, resolvingAgainstBaseURL: false)
    else { return false }
    let file = String(components.path.dropFirst())
    let key = components.queryItems?.first { $0.name == "k" }?.value ?? ""
    next(loadingRequest, key: key, file: file)
    return true
  }

  func resourceLoader(
    _ resourceLoader: AVAssetResourceLoader,
    didCancel loadingRequest: AVAssetResourceLoadingRequest
  ) {
    for (request, read) in reads where read.loading === loadingRequest {
      read.timeout.cancel()
      reads.removeValue(forKey: request)
    }
  }

  /// Drop everything being read: the item it was for is gone.
  func reset() {
    queue.async {
      for read in self.reads.values {
        read.timeout.cancel()
        if !read.loading.isCancelled && !read.loading.isFinished {
          read.loading.finishLoading()
        }
      }
      self.reads = [:]
      self.totals = [:]
    }
  }

  /// Ask for the next piece this request wants, or finish it.
  private func next(_ loading: AVAssetResourceLoadingRequest, key: String, file: String) {
    var start: Int64 = 0
    // A request for the content's type and length alone still needs a piece
    // to be asked for, as they come with one.
    var length: Int64 = 2
    if let data = loading.dataRequest {
      start = data.currentOffset
      var end: Int64?
      if !data.requestsAllDataToEndOfResource {
        end = data.requestedOffset + Int64(data.requestedLength)
      }
      if let total = totals[file] {
        end = min(end ?? total, total)
      }
      length = min(Self.maxRead, (end ?? start + Self.maxRead) - start)
      if length <= 0 {
        if let total = totals[file] {
          describe(loading, total: total, mime: nil)
        }
        loading.finishLoading()
        return
      }
    }
    lastRequest += 1
    let request = lastRequest
    let timeout = DispatchWorkItem { [weak self] in
      self?.fail(request, "The file took too long to read.")
    }
    reads[request] = Read(loading: loading, key: key, file: file, timeout: timeout)
    queue.asyncAfter(deadline: .now() + Self.patience, execute: timeout)
    PlayerEvents.shared.send(
      PlayerEventOut(kind: "read", request: request, file: file, start: start, len: length))
  }

  /// A piece the shell has read. An answer to a read that was dropped or has
  /// timed out is ignored.
  func answer(request: UInt64, total: Int64, mime: String, data: String, error: String?) {
    queue.async {
      if let error {
        self.fail(request, error)
        return
      }
      guard let read = self.reads.removeValue(forKey: request) else { return }
      read.timeout.cancel()
      let loading = read.loading
      if loading.isCancelled || loading.isFinished { return }
      guard let bytes = Data(base64Encoded: data) else {
        self.give(up: read, "A piece of the file came garbled.")
        return
      }
      self.totals[read.file] = total
      self.describe(loading, total: total, mime: mime)
      guard let wanted = loading.dataRequest else {
        loading.finishLoading()
        return
      }
      var end = total
      if !wanted.requestsAllDataToEndOfResource {
        end = min(end, wanted.requestedOffset + Int64(wanted.requestedLength))
      }
      let room = max(0, end - wanted.currentOffset)
      if bytes.isEmpty && room > 0 {
        // Asking again would only go round.
        self.give(up: read, "The file ended too soon.")
        return
      }
      wanted.respond(with: Data(bytes.prefix(Int(min(Int64(bytes.count), room)))))
      if wanted.currentOffset >= end {
        loading.finishLoading()
      } else {
        self.next(loading, key: read.key, file: read.file)
      }
    }
  }

  private func describe(_ loading: AVAssetResourceLoadingRequest, total: Int64, mime: String?) {
    guard let information = loading.contentInformationRequest else { return }
    if let mime { information.contentType = Self.uti(mime) }
    information.contentLength = total
    information.isByteRangeAccessSupported = true
  }

  /// AVFoundation wants a type identifier, not a MIME type.
  private static func uti(_ mime: String) -> String {
    let plain = String(mime.prefix { $0 != ";" }).trimmingCharacters(in: .whitespaces).lowercased()
    switch plain {
    case "audio/mpeg", "audio/mp3":
      return "public.mp3"
    case "audio/mp4", "audio/x-m4a", "audio/m4a":
      return "com.apple.m4a-audio"
    default:
      if let type = UTType(mimeType: plain), !type.isDynamic { return type.identifier }
      return "public.audio"
    }
  }

  private func fail(_ request: UInt64, _ message: String) {
    guard let read = reads.removeValue(forKey: request) else { return }
    read.timeout.cancel()
    give(up: read, message)
  }

  private func give(up read: Read, _ message: String) {
    // The player is told first, so that it knows why when the item fails.
    let key = read.key
    DispatchQueue.main.async { AudioPlayer.shared.readFailed(key: key) }
    if read.loading.isCancelled || read.loading.isFinished { return }
    read.loading.finishLoading(
      with: NSError(
        domain: "app.jatayu.phone.player", code: 1,
        userInfo: [NSLocalizedDescriptionKey: message]))
  }
}

// ---- the player ----------------------------------------------------------------

/// Main thread only.
final class AudioPlayer: NSObject {
  static let shared = AudioPlayer()

  /// One for the life of the app. Replaced only when the system's media
  /// services have been reset, which leaves the old one dead.
  private var player = AVPlayer()
  private var timeObserver: Any?
  private var controlObservation: NSKeyValueObservation?

  /// What is loaded; nil when nothing is.
  private var current: PlayerLoadArgs?
  private var item: AVPlayerItem?
  private var itemObservations: [NSKeyValueObservation] = []
  private var artwork: MPMediaItemArtwork?

  private var speed = 1.0
  private var volume = 1.0
  private var hasNext = false
  private var held = false

  /// It is meant to be playing.
  private var wanting = false
  /// The player has been told to play and not since to stop, so a pause
  /// seen now is the system's own.
  private var running = false
  /// The item is not yet where it is to start.
  private var placing = false
  private var seeking = false
  private var seeks = 0
  /// The last position known, which outlives an item that fails.
  private var lastMs: Int64 = 0
  private var ended = false
  /// This load's item has been ready at least once.
  private var everReady = false
  /// One new item has been tried since the last play was asked for, or since
  /// it last played well.
  private var retried = false
  /// Where the item that was tried took over.
  private var retriedMs: Int64 = 0
  private var reported = false
  private var readError = false
  private var interrupted = false
  private var pausedBySystem: Date?

  private var sessionTaken = false
  private var background = UIBackgroundTaskIdentifier.invalid
  private var targets: [(MPRemoteCommand, Any)] = []

  private override init() {
    super.init()
    // The sound goes to a television as sound, not as a film.
    player.allowsExternalPlayback = false
    observePlayer()
    observeSystem()
  }

  // ---- orders ------------------------------------------------------------------

  func load(_ args: PlayerLoadArgs) {
    dropItem()
    PlayerLoader.shared.reset()
    current = args
    artwork = nil
    speed = args.speed
    volume = args.volume
    hasNext = args.hasNext
    lastMs = max(0, args.startMs)
    ended = false
    everReady = false
    retried = false
    reported = false
    interrupted = false
    pausedBySystem = nil
    wanting = args.play && !held
    player.volume = Float(volume)
    player.defaultRate = Float(speed)
    addCommands()
    // The one before may have ended with the phone locked, and iOS would
    // suspend the app before this one makes a sound.
    if wanting { beginBackground() }
    buildItem()
    publish()
  }

  func setArtwork(key: String, data: String) {
    guard current?.key == key, let bytes = Data(base64Encoded: data),
      let image = UIImage(data: bytes)
    else { return }
    artwork = MPMediaItemArtwork(boundsSize: image.size) { _ in image }
    updateNowPlaying()
  }

  func play() {
    guard current != nil, !held else { return }
    retried = false
    interrupted = false
    pausedBySystem = nil
    wanting = true
    beginBackground()
    if item == nil || item?.status == .failed || reported {
      reported = false
      buildItem()
    } else {
      if ended { seek(to: 0) }
      start()
    }
    publish()
  }

  func pause() {
    wanting = false
    running = false
    interrupted = false
    pausedBySystem = nil
    player.pause()
    endBackground()
    publish()
  }

  func seek(to ms: Int64) {
    guard current != nil else { return }
    var target = max(0, ms)
    if let length = itemDurationMs() { target = min(target, length) }
    lastMs = target
    ended = false
    // An item not yet placed takes the new position when it is.
    if !placing, let item, item.status == .readyToPlay {
      seeks += 1
      let mine = seeks
      seeking = true
      seekPlayer(to: target) { [weak self] in
        guard let self, mine == self.seeks else { return }
        self.seeking = false
        self.publish()
      }
    }
    publish()
  }

  func setSpeed(_ speed: Double) {
    self.speed = speed
    player.defaultRate = Float(speed)
    if running { player.rate = Float(speed) }
    publish()
  }

  func setVolume(_ volume: Double) {
    self.volume = volume
    player.volume = Float(volume)
  }

  func setHasNext(_ hasNext: Bool) {
    self.hasNext = hasNext
    if !targets.isEmpty {
      MPRemoteCommandCenter.shared().nextTrackCommand.isEnabled = hasNext
    }
  }

  func setSkipLengths(backMs: Int64, forwardMs: Int64) {
    guard current != nil else { return }
    current?.skipBackMs = backMs
    current?.skipForwardMs = forwardMs
    addCommands()
  }

  func hold(_ held: Bool) {
    self.held = held
    if held { pause() }
  }

  /// `keepSession` while something else in the app plays through the session,
  /// which giving it back would stop.
  func unload(keepSession: Bool) {
    dropItem()
    PlayerLoader.shared.reset()
    player.replaceCurrentItem(with: nil)
    current = nil
    artwork = nil
    wanting = false
    interrupted = false
    removeCommands()
    let center = MPNowPlayingInfoCenter.default()
    center.nowPlayingInfo = nil
    center.playbackState = .stopped
    // A conversation, a dictation or a reading aloud has the session, and it
    // is not this one's to give back.
    if sessionTaken && !held && !keepSession {
      try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
    sessionTaken = false
    endBackground()
  }

  func readFailed(key: String) {
    if current?.key == key { readError = true }
  }

  // ---- the item ------------------------------------------------------------------

  /// A new item for what is loaded, starting at the last position. It plays
  /// once it is ready and placed, if it is meant to.
  private func buildItem() {
    dropItem()
    guard let current, let url = PlayerLoader.url(file: current.file, key: current.key)
    else { return }
    readError = false
    placing = true
    let asset = AVURLAsset(url: url)
    asset.resourceLoader.setDelegate(PlayerLoader.shared, queue: PlayerLoader.shared.queue)
    let item = AVPlayerItem(asset: asset)
    item.audioTimePitchAlgorithm = .timeDomain
    self.item = item
    itemObservations = [
      item.observe(\.status, options: [.new]) { [weak self] item, _ in
        DispatchQueue.main.async { self?.statusChanged(item) }
      },
      item.observe(\.duration, options: [.new]) { [weak self] item, _ in
        DispatchQueue.main.async {
          guard let self, item === self.item else { return }
          self.publish()
        }
      },
    ]
    player.replaceCurrentItem(with: item)
  }

  private func dropItem() {
    for observation in itemObservations { observation.invalidate() }
    itemObservations = []
    item = nil
    placing = false
    seeking = false
    seeks += 1
    running = false
    player.pause()
  }

  private func statusChanged(_ item: AVPlayerItem) {
    guard item === self.item else { return }
    switch item.status {
    case .readyToPlay:
      everReady = true
      if placing { place(item) }
    case .failed:
      failed(item.error, whilePlaying: wanting || justPausedBySystem())
    default:
      break
    }
  }

  /// Take a ready item to where it is to start, and only then play.
  private func place(_ item: AVPlayerItem) {
    let target = lastMs
    let placed: () -> Void = { [weak self] in
      guard let self, item === self.item, self.placing else { return }
      // A seek was asked for while this one was on its way.
      if self.lastMs != target {
        self.place(item)
        return
      }
      self.placing = false
      self.start()
      self.publish()
    }
    if target > 0 {
      seekPlayer(to: target, then: placed)
    } else {
      placed()
    }
  }

  /// Seek with a little tolerance, and say on the main thread when done.
  private func seekPlayer(to ms: Int64, then done: @escaping () -> Void) {
    let tolerance = CMTime(seconds: 0.1, preferredTimescale: 1000)
    player.seek(
      to: CMTime(value: ms, timescale: 1000), toleranceBefore: tolerance, toleranceAfter: tolerance
    ) { _ in
      DispatchQueue.main.async(execute: done)
    }
  }

  /// Make the sound, if it is meant to be made and the item is ready for it.
  private func start() {
    guard wanting, !placing, let item, item.status == .readyToPlay else { return }
    let session = AVAudioSession.sharedInstance()
    do {
      try session.setCategory(.playback, mode: .spokenAudio)
      try session.setActive(true)
    } catch {
      NSLog("Jatayu: the audio session could not be taken: \(error.localizedDescription)")
      wanting = false
      endBackground()
      return
    }
    sessionTaken = true
    running = true
    player.defaultRate = Float(speed)
    // With little buffered, `play` waits for more where `playImmediately`
    // would stall.
    if item.isPlaybackLikelyToKeepUp {
      player.playImmediately(atRate: Float(speed))
    } else {
      player.play()
    }
    if player.timeControlStatus == .playing { endBackground() }
  }

  /// The item cannot go on. After a long sleep a new one usually can, so one
  /// is tried before the failure is said.
  private func failed(_ error: Error?, whilePlaying: Bool) {
    guard current != nil, !reported else { return }
    // A paused item that had played is left until the next play, which
    // builds another.
    if !whilePlaying && everReady { return }
    let format = !readError && Self.isFormatError(error)
    if !format && !retried {
      retried = true
      retriedMs = lastMs
      wanting = whilePlaying && !held
      if wanting { beginBackground() }
      buildItem()
      publish()
      return
    }
    reported = true
    // Said ahead of the pause that comes of it, which would otherwise look
    // like one somebody asked for.
    let unsupported = format || (!readError && !everReady)
    PlayerEvents.shared.send(
      PlayerEventOut(
        kind: "failed", key: current?.key,
        reason: unsupported ? "unsupported" : "read",
        message: unsupported
          ? "This phone cannot play this kind of file." : "The file could not be read."))
    wanting = false
    running = false
    player.pause()
    endBackground()
    publish()
  }

  private static func isFormatError(_ error: Error?) -> Bool {
    guard let error = error as NSError?, error.domain == AVFoundationErrorDomain,
      let code = AVError.Code(rawValue: error.code)
    else { return false }
    switch code {
    case .fileFormatNotRecognized, .decoderNotFound, .decodeFailed, .fileFailedToParse,
      .contentIsNotAuthorized:
      return true
    default:
      return false
    }
  }

  // ---- what it says ------------------------------------------------------------

  private func positionMs() -> Int64 {
    if !placing, !seeking, let item, item.status == .readyToPlay {
      let seconds = player.currentTime().seconds
      if seconds.isFinite { lastMs = max(0, Int64(seconds * 1000)) }
    }
    return lastMs
  }

  private func itemDurationMs() -> Int64? {
    guard let seconds = item?.duration.seconds, seconds.isFinite, seconds > 0 else { return nil }
    return Int64(seconds * 1000)
  }

  private func durationMs() -> Int64? {
    itemDurationMs() ?? current?.durationMs
  }

  private func publish() {
    updateNowPlaying()
    sendState()
  }

  private func sendState() {
    guard let current else { return }
    PlayerEvents.shared.send(
      PlayerEventOut(
        kind: "state", key: current.key, positionMs: positionMs(), durationMs: durationMs(),
        playing: wanting, buffering: wanting && player.timeControlStatus != .playing))
  }

  /// Told only when something changes: the system counts the time on from
  /// the elapsed time and the rate.
  private func updateNowPlaying() {
    guard let current else { return }
    let advancing = wanting && player.timeControlStatus == .playing
    var info: [String: Any] = [
      MPMediaItemPropertyTitle: current.title,
      MPMediaItemPropertyArtist: current.source,
      MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(positionMs()) / 1000,
      MPNowPlayingInfoPropertyPlaybackRate: advancing ? speed : 0.0,
      MPNowPlayingInfoPropertyDefaultPlaybackRate: speed,
      MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
    ]
    if let length = durationMs() {
      info[MPMediaItemPropertyPlaybackDuration] = Double(length) / 1000
    }
    if let artwork { info[MPMediaItemPropertyArtwork] = artwork }
    let center = MPNowPlayingInfoCenter.default()
    center.nowPlayingInfo = info
    center.playbackState = wanting ? .playing : .paused
  }

  // ---- what the player does ------------------------------------------------------

  private func observePlayer() {
    controlObservation = player.observe(\.timeControlStatus, options: [.new]) {
      [weak self] _, _ in
      DispatchQueue.main.async { self?.controlChanged() }
    }
    timeObserver = player.addPeriodicTimeObserver(
      forInterval: CMTime(value: 1, timescale: 2), queue: .main
    ) { [weak self] _ in
      guard let self, self.wanting, self.player.timeControlStatus == .playing else { return }
      self.sendState()
      // Over whatever it was: the next one, hours later, may try again too.
      if self.retried && self.lastMs - self.retriedMs > 30_000 { self.retried = false }
    }
  }

  private func controlChanged() {
    guard current != nil else { return }
    switch player.timeControlStatus {
    case .playing:
      endBackground()
    case .paused:
      if running {
        running = false
        wanting = false
        pausedBySystem = Date()
        endBackground()
      }
    default:
      break
    }
    publish()
  }

  /// iOS may pause the player just before it says why.
  private func justPausedBySystem() -> Bool {
    guard let pausedBySystem else { return false }
    return Date().timeIntervalSince(pausedBySystem) < 1
  }

  private func observeSystem() {
    let center = NotificationCenter.default
    // The app has one player for its whole life, so these are never removed.
    center.addObserver(forName: .AVPlayerItemDidPlayToEndTime, object: nil, queue: .main) {
      [weak self] note in
      self?.playedToEnd(note)
    }
    center.addObserver(forName: .AVPlayerItemFailedToPlayToEndTime, object: nil, queue: .main) {
      [weak self] note in
      guard let self, let item = self.item, note.object as AnyObject? === item else { return }
      let error = note.userInfo?[AVPlayerItemFailedToPlayToEndTimeErrorKey] as? Error
      self.failed(error, whilePlaying: self.wanting || self.justPausedBySystem())
    }
    center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) {
      [weak self] note in
      self?.interruption(note)
    }
    center.addObserver(forName: AVAudioSession.routeChangeNotification, object: nil, queue: .main) {
      [weak self] note in
      guard let self, self.current != nil,
        let raw = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt,
        AVAudioSession.RouteChangeReason(rawValue: raw) == .oldDeviceUnavailable
      else { return }
      // The AirPods were taken out: it must not go on from the loudspeaker.
      self.pause()
    }
    center.addObserver(
      forName: AVAudioSession.mediaServicesWereResetNotification, object: nil, queue: .main
    ) { [weak self] _ in
      self?.mediaServicesReset()
    }
  }

  private func playedToEnd(_ note: Notification) {
    guard let current, let item, note.object as AnyObject? === item else { return }
    wanting = false
    running = false
    ended = true
    // The shell takes a moment to load what comes next, and with the phone
    // locked iOS would suspend the app in that silence.
    beginBackground()
    DispatchQueue.main.asyncAfter(deadline: .now() + 10) { [weak self] in
      guard let self, !self.wanting else { return }
      self.endBackground()
    }
    publish()
    PlayerEvents.shared.send(PlayerEventOut(kind: "ended", key: current.key))
  }

  private func interruption(_ note: Notification) {
    guard current != nil, let raw = note.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt,
      let type = AVAudioSession.InterruptionType(rawValue: raw)
    else { return }
    switch type {
    case .began:
      let was = wanting || justPausedBySystem()
      pause()
      interrupted = was
    case .ended:
      let options = AVAudioSession.InterruptionOptions(
        rawValue: note.userInfo?[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0)
      let resume = interrupted && options.contains(.shouldResume)
      interrupted = false
      if resume { play() }
    @unknown default:
      break
    }
  }

  /// Everything of the system's that was made before is dead: make the
  /// player and the item again where they were.
  private func mediaServicesReset() {
    let was = wanting || justPausedBySystem()
    controlObservation?.invalidate()
    if let timeObserver { player.removeTimeObserver(timeObserver) }
    dropItem()
    player = AVPlayer()
    player.allowsExternalPlayback = false
    player.volume = Float(volume)
    player.defaultRate = Float(speed)
    observePlayer()
    sessionTaken = false
    guard current != nil else { return }
    PlayerLoader.shared.reset()
    removeCommands()
    addCommands()
    wanting = was && !held
    reported = false
    if wanting { beginBackground() }
    buildItem()
    publish()
  }

  // ---- time in the background -----------------------------------------------------

  /// A press that woke the app gives it only a moment, and it is suspended
  /// again unless sound has begun.
  private func beginBackground() {
    guard background == .invalid else { return }
    background = UIApplication.shared.beginBackgroundTask(withName: "player") { [weak self] in
      self?.endBackground()
    }
  }

  private func endBackground() {
    guard background != .invalid else { return }
    UIApplication.shared.endBackgroundTask(background)
    background = .invalid
  }

  // ---- the system's controls --------------------------------------------------------

  /// Added with the first item and taken away with the last, so that they do
  /// not stand in front of the controls of a film playing in the page.
  private func addCommands() {
    guard let current else { return }
    let center = MPRemoteCommandCenter.shared()
    center.skipBackwardCommand.preferredIntervals = [
      NSNumber(value: Double(current.skipBackMs) / 1000)
    ]
    center.skipForwardCommand.preferredIntervals = [
      NSNumber(value: Double(current.skipForwardMs) / 1000)
    ]
    if targets.isEmpty {
      add(center.playCommand) { player, _ in player.play() }
      add(center.pauseCommand) { player, _ in player.pause() }
      // What the AirPods send.
      add(center.togglePlayPauseCommand) { player, _ in
        if player.wanting { player.pause() } else { player.play() }
      }
      add(center.skipBackwardCommand) { player, _ in
        player.systemSeek(to: player.positionMs() - (player.current?.skipBackMs ?? 0))
      }
      add(center.skipForwardCommand) { player, _ in
        player.systemSeek(to: player.positionMs() + (player.current?.skipForwardMs ?? 0))
      }
      add(center.changePlaybackPositionCommand) { player, event in
        guard let event = event as? MPChangePlaybackPositionCommandEvent else { return }
        player.systemSeek(to: Int64(event.positionTime * 1000))
      }
      add(center.nextTrackCommand) { player, _ in
        PlayerEvents.shared.send(PlayerEventOut(kind: "next", key: player.current?.key))
      }
    }
    center.nextTrackCommand.isEnabled = hasNext
  }

  private func add(
    _ command: MPRemoteCommand,
    _ act: @escaping (AudioPlayer, MPRemoteCommandEvent) -> Void
  ) {
    command.isEnabled = true
    let target = command.addTarget { [weak self] event in
      // The press must be acted on before it is answered: the app may be
      // suspended again straight after.
      let handle: () -> MPRemoteCommandHandlerStatus = {
        guard let self, self.current != nil, !self.held else { return .commandFailed }
        act(self, event)
        return .success
      }
      if Thread.isMainThread { return handle() }
      return DispatchQueue.main.sync(execute: handle)
    }
    targets.append((command, target))
  }

  private func removeCommands() {
    for (command, target) in targets { command.removeTarget(target) }
    targets = []
  }

  /// A skip or the scrubber: the shell is told, as it did not ask for it.
  private func systemSeek(to ms: Int64) {
    let from = positionMs()
    var to = max(0, ms)
    if let length = itemDurationMs() { to = min(to, length) }
    PlayerEvents.shared.send(
      PlayerEventOut(kind: "seeked", key: current?.key, fromMs: from, toMs: to))
    seek(to: to)
  }
}
