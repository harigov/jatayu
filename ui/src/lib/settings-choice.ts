/**
 * Whether a choice between `labels` is drawn as a segmented control, all of it
 * on show, or as a menu. At most five, and few enough letters between them to
 * fit a phone's width: "Never, 1 min, 5 min, 15 min, 1 hour" is one,
 * "Press to start and stop, Hold to talk" is not.
 */
export function drawsAsSegments(labels: readonly string[]): boolean {
  return (
    labels.length >= 2 &&
    labels.length <= 5 &&
    labels.reduce((sum, label) => sum + label.length, 0) <= 32
  )
}
