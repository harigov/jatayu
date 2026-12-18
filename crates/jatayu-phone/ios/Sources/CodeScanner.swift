// Reading the QR code another computer shows, to connect to it: the camera
// full screen with a prompt over it and a Cancel button.
//
// Why AVFoundation and not VisionKit's `DataScannerViewController`: that one
// is not offered on every iPhone that runs iOS 16. A metadata output that
// looks for `.qr` is, and it is all that is needed.
//
// The camera is asked for here, before anything is shown, so that a refusal
// is said in words rather than met as a black screen.
//
// Command: `scanCode { prompt }` -> `{ text }`, the first code read, or
// `null` when the person backed out. `text` is always written, `null`
// included.

import AVFoundation
import Foundation
import Tauri
import UIKit

struct ScanCodeArgs: Decodable {
  let prompt: String
}

struct ScanCodeOut: Encodable {
  var text: String?

  enum CodingKeys: String, CodingKey {
    case text
  }

  func encode(to encoder: Encoder) throws {
    var c = encoder.container(keyedBy: CodingKeys.self)
    try c.encode(text, forKey: .text)
  }
}

/// The scanning screen. It owns the capture session and says how it ended
/// exactly once: `finish` is called with the text, or `nil` for Cancel.
@MainActor
final class CodeScannerController: UIViewController, AVCaptureMetadataOutputObjectsDelegate {
  private let session = AVCaptureSession()
  private let sessionQueue = DispatchQueue(label: "app.jatayu.code-scanner")
  private let prompt: String
  private var finish: ((String?) -> Void)?
  private var preview: AVCaptureVideoPreviewLayer?

  init(prompt: String, finish: @escaping (String?) -> Void) {
    self.prompt = prompt
    self.finish = finish
    super.init(nibName: nil, bundle: nil)
    // Full screen, so that a swipe down cannot close it without an answer.
    modalPresentationStyle = .fullScreen
  }

  required init?(coder: NSCoder) { fatalError("not made from a storyboard") }

  /// Wire the camera to the session. False when this phone has no camera
  /// that can read codes.
  func configure() -> Bool {
    guard let device = AVCaptureDevice.default(for: .video),
      let input = try? AVCaptureDeviceInput(device: device),
      session.canAddInput(input)
    else { return false }
    session.addInput(input)
    let output = AVCaptureMetadataOutput()
    guard session.canAddOutput(output) else { return false }
    session.addOutput(output)
    // The types can only be named once the output is part of the session.
    guard output.availableMetadataObjectTypes.contains(.qr) else { return false }
    output.setMetadataObjectsDelegate(self, queue: .main)
    output.metadataObjectTypes = [.qr]
    return true
  }

  override func viewDidLoad() {
    super.viewDidLoad()
    view.backgroundColor = .black

    let layer = AVCaptureVideoPreviewLayer(session: session)
    layer.videoGravity = .resizeAspectFill
    view.layer.addSublayer(layer)
    preview = layer

    let backing = UIView()
    backing.backgroundColor = UIColor.black.withAlphaComponent(0.6)
    backing.layer.cornerRadius = 12
    backing.translatesAutoresizingMaskIntoConstraints = false
    let label = UILabel()
    label.text = prompt
    label.textColor = .white
    label.font = .preferredFont(forTextStyle: .headline)
    label.numberOfLines = 0
    label.textAlignment = .center
    label.translatesAutoresizingMaskIntoConstraints = false
    backing.addSubview(label)
    view.addSubview(backing)

    var config = UIButton.Configuration.filled()
    config.title = "Cancel"
    config.baseBackgroundColor = UIColor.black.withAlphaComponent(0.6)
    config.baseForegroundColor = .white
    config.cornerStyle = .capsule
    let cancel = UIButton(configuration: config)
    // UIKit calls an action on the main thread; said so explicitly, for an
    // SDK whose handler type is not marked as the main actor's.
    cancel.addAction(
      UIAction { [weak self] _ in MainActor.assumeIsolated { self?.end(with: nil) } },
      for: .touchUpInside)
    cancel.translatesAutoresizingMaskIntoConstraints = false
    view.addSubview(cancel)

    let safe = view.safeAreaLayoutGuide
    NSLayoutConstraint.activate([
      backing.topAnchor.constraint(equalTo: safe.topAnchor, constant: 16),
      backing.leadingAnchor.constraint(equalTo: safe.leadingAnchor, constant: 16),
      backing.trailingAnchor.constraint(equalTo: safe.trailingAnchor, constant: -16),
      label.topAnchor.constraint(equalTo: backing.topAnchor, constant: 12),
      label.bottomAnchor.constraint(equalTo: backing.bottomAnchor, constant: -12),
      label.leadingAnchor.constraint(equalTo: backing.leadingAnchor, constant: 16),
      label.trailingAnchor.constraint(equalTo: backing.trailingAnchor, constant: -16),
      cancel.centerXAnchor.constraint(equalTo: safe.centerXAnchor),
      cancel.bottomAnchor.constraint(equalTo: safe.bottomAnchor, constant: -24),
      cancel.widthAnchor.constraint(greaterThanOrEqualToConstant: 140),
      cancel.heightAnchor.constraint(greaterThanOrEqualToConstant: 48),
    ])
  }

  override func viewDidLayoutSubviews() {
    super.viewDidLayoutSubviews()
    preview?.frame = view.bounds
  }

  override func viewDidAppear(_ animated: Bool) {
    super.viewDidAppear(animated)
    // Apple asks for `startRunning` off the main thread: it blocks.
    let session = self.session
    sessionQueue.async { session.startRunning() }
  }

  nonisolated func metadataOutput(
    _ output: AVCaptureMetadataOutput,
    didOutput metadataObjects: [AVMetadataObject],
    from connection: AVCaptureConnection
  ) {
    // Delivered on the main queue, as asked in `configure`.
    MainActor.assumeIsolated {
      for object in metadataObjects {
        if let code = object as? AVMetadataMachineReadableCodeObject,
          code.type == .qr, let text = code.stringValue
        {
          UINotificationFeedbackGenerator().notificationOccurred(.success)
          end(with: text)
          return
        }
      }
    }
  }

  /// Stop the camera, close the screen and answer, once: a code read while
  /// Cancel is being tapped finds `finish` already gone.
  private func end(with text: String?) {
    guard let done = finish else { return }
    finish = nil
    let session = self.session
    sessionQueue.async { session.stopRunning() }
    dismiss(animated: true) { done(text) }
  }
}

extension PhonePlugin {
  @objc public func scanCode(_ invoke: Invoke) throws {
    let args = try invoke.parseArgs(ScanCodeArgs.self)
    let denied =
      "The camera is not allowed for Jatayu. Allow it in Settings, or paste the link instead."
    switch AVCaptureDevice.authorizationStatus(for: .video) {
    case .authorized:
      Task { @MainActor in self.presentScanner(args.prompt, invoke) }
    case .notDetermined:
      AVCaptureDevice.requestAccess(for: .video) { granted in
        Task { @MainActor in
          if granted {
            self.presentScanner(args.prompt, invoke)
          } else {
            invoke.reject(denied)
          }
        }
      }
    default:
      invoke.reject(denied)
    }
  }

  @MainActor
  private func presentScanner(_ prompt: String, _ invoke: Invoke) {
    let noCamera = "This phone cannot scan codes. Paste the link instead."
    var top = manager.viewController
    while let shown = top?.presentedViewController, !shown.isBeingDismissed {
      top = shown
    }
    guard let presenter = top else {
      invoke.reject(noCamera)
      return
    }
    let scanner = CodeScannerController(prompt: prompt) { text in
      invoke.resolve(ScanCodeOut(text: text))
    }
    guard scanner.configure() else {
      invoke.reject(noCamera)
      return
    }
    // `presenter` holds the scanner while it is up, and the scanner holds
    // its session and the answer.
    presenter.present(scanner, animated: true)
  }
}
