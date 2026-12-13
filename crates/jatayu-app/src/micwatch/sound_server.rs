//! Which streams on the sound server are another program using the
//! microphone.

use super::MicUser;

/// Programs that open the microphone to show a level or to route audio, not
/// to talk. Matched case-insensitively, as a substring, against a stream's
/// executable, application id and application name -- substring because
/// the same program is `pavucontrol` as an executable, `org.pulseaudio.pavucontrol`
/// as an id and "PulseAudio Volume Control" as a name, and the executable
/// is the one that is reliably present.
///
/// `plasmashell` is on the list because KDE's sound applet draws its
/// microphone meter from inside the shell, and the shell has no stream of
/// its own that means anything else.
const PLUMBING: &[&str] = &[
    "pavucontrol",
    "pwvucontrol",
    "easyeffects",
    "pulseeffects",
    "helvum",
    "qpwgraph",
    "coppwr",
    "gnome-control-center",
    "plasma-pa",
    "plasmashell",
    "kmix",
];

/// Decide whether one object on the sound server is another program using
/// the microphone. `props` looks up a PipeWire property by name; `own_pid`
/// is this process's id.
///
/// Counts only a stream that *captures* (`Stream/Input/Audio`: a program
/// reading from an input), and not:
///
/// - ours -- the meeting recording opens the microphone through cpal, and
///   would otherwise start a call about itself the moment it began. A
///   stream's own properties do not always carry the process id (that lives
///   on the client object, and only some clients copy it down), so cpal's
///   own mark is checked too: it puts every stream it opens in the node
///   group `cpal-{pid}`;
/// - one reading what a sink plays rather than a microphone
///   (`stream.capture.sink`, `stream.monitor`, or `node.passive`, which is
///   what a program sets on a stream it only wants while something else
///   is already running) -- that is a screen recorder or a loopback, not a
///   person speaking;
/// - a volume meter or an audio routing tool ([`PLUMBING`], or a stream
///   named "Peak detect", which is what PipeWire's own level metering
///   calls its streams whoever opens them).
pub(super) fn mic_user(props: &dyn Fn(&str) -> Option<String>, own_pid: u32) -> Option<MicUser> {
    if props("media.class").as_deref() != Some("Stream/Input/Audio") {
        return None;
    }
    let pid = props("application.process.id").and_then(|p| p.trim().parse::<u32>().ok());
    if pid == Some(own_pid) || props("node.group") == Some(format!("cpal-{own_pid}")) {
        return None;
    }
    let is_true = |key: &str| props(key).is_some_and(|v| v.trim().eq_ignore_ascii_case("true"));
    if is_true("stream.capture.sink") || is_true("stream.monitor") || is_true("node.passive") {
        return None;
    }
    if props("media.name").is_some_and(|n| n.trim().eq_ignore_ascii_case("Peak detect")) {
        return None;
    }
    let lowered = |key: &str| props(key).map(|v| v.to_lowercase());
    let identities = [
        lowered("application.process.binary"),
        lowered("application.id"),
        lowered("application.name"),
    ];
    let is_plumbing =
        identities.iter().flatten().any(|id| PLUMBING.iter().any(|tool| id.contains(tool)));
    if is_plumbing {
        return None;
    }
    let named = |key: &str| props(key).map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let app = named("application.name")
        .or_else(|| named("application.process.binary"))
        .or_else(|| named("node.name"));
    Some(MicUser { app, pid, id: None })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: u32 = 4242;

    /// Look properties up in a list of pairs.
    fn props(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key| pairs.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_owned())
    }

    #[test]
    fn a_browsers_webrtc_stream_counts() {
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("application.name", "Firefox"),
            ("application.process.binary", "firefox"),
            ("application.process.id", "9001"),
            ("node.name", "Firefox"),
            ("media.name", "AudioStream"),
        ]);
        assert_eq!(
            mic_user(&p, OWN),
            Some(MicUser { app: Some("Firefox".into()), pid: Some(9001), id: None })
        );
    }

    #[test]
    fn the_name_falls_back_to_the_binary_then_the_node() {
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("application.process.binary", "zoom"),
            ("node.name", "ZOOM VoiceEngine"),
        ]);
        assert_eq!(mic_user(&p, OWN).unwrap().app.as_deref(), Some("zoom"));
        let p = props(&[("media.class", "Stream/Input/Audio"), ("node.name", "ZOOM VoiceEngine")]);
        assert_eq!(mic_user(&p, OWN).unwrap().app.as_deref(), Some("ZOOM VoiceEngine"));
        let p = props(&[("media.class", "Stream/Input/Audio")]);
        assert_eq!(mic_user(&p, OWN), Some(MicUser { app: None, pid: None, id: None }));
    }

    #[test]
    fn our_own_recording_is_not_another_program() {
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("application.name", "Jatayu"),
            ("application.process.id", "4242"),
        ]);
        assert_eq!(mic_user(&p, OWN), None);
        // No process id on the stream, only cpal's own group.
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("node.name", "jatayu-app"),
            ("node.group", "cpal-4242"),
        ]);
        assert_eq!(mic_user(&p, OWN), None);
        // Another program's cpal stream is still another program.
        let p = props(&[("media.class", "Stream/Input/Audio"), ("node.group", "cpal-77")]);
        assert!(mic_user(&p, OWN).is_some());
    }

    #[test]
    fn a_volume_meter_is_not_a_call() {
        for (binary, id, name) in [
            ("pavucontrol", "org.pulseaudio.pavucontrol", "PulseAudio Volume Control"),
            ("pwvucontrol", "", "Pipewire Volume Control"),
            ("easyeffects", "com.github.wwmm.easyeffects", "Easy Effects"),
            ("gnome-control-center", "", "Settings"),
            ("Plasma-PA", "", ""),
        ] {
            // Any one of the three is enough, and case does not matter.
            let p = |key: &str| match key {
                "media.class" => Some("Stream/Input/Audio".to_owned()),
                "application.process.binary" => Some(binary.to_owned()),
                "application.id" => Some(id.to_owned()),
                "application.name" => Some(name.to_owned()),
                _ => None,
            };
            assert_eq!(mic_user(&p, OWN), None, "{binary}");
        }
        // By id alone.
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("application.id", "org.pipewire.Helvum"),
        ]);
        assert_eq!(mic_user(&p, OWN), None);
    }

    #[test]
    fn a_peak_detect_stream_is_not_a_call() {
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("application.name", "Some Mixer"),
            ("media.name", "Peak detect"),
        ]);
        assert_eq!(mic_user(&p, OWN), None);
    }

    #[test]
    fn a_stream_reading_a_sink_is_not_a_microphone() {
        for key in ["stream.capture.sink", "stream.monitor", "node.passive"] {
            let p = |k: &str| match k {
                "media.class" => Some("Stream/Input/Audio".to_owned()),
                "application.name" => Some("OBS".to_owned()),
                k if k == key => Some("true".to_owned()),
                _ => None,
            };
            assert_eq!(mic_user(&p, OWN), None, "{key}");
        }
        // "false" is a way of saying nothing.
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("application.name", "OBS"),
            ("stream.capture.sink", "false"),
        ]);
        assert!(mic_user(&p, OWN).is_some());
    }

    #[test]
    fn only_capturing_streams_count() {
        for class in [
            "Stream/Output/Audio",
            "Audio/Source",
            "Audio/Sink",
            "Video/Source",
            "Stream/Input/Video",
        ] {
            let p = |k: &str| match k {
                "media.class" => Some(class.to_owned()),
                "application.name" => Some("Spotify".to_owned()),
                _ => None,
            };
            assert_eq!(mic_user(&p, OWN), None, "{class}");
        }
        assert_eq!(mic_user(&|_: &str| None, OWN), None);
    }

    #[test]
    fn a_pid_that_is_not_a_number_is_not_ours() {
        let p = props(&[
            ("media.class", "Stream/Input/Audio"),
            ("application.name", "Weird"),
            ("application.process.id", "not-a-number"),
        ]);
        assert_eq!(
            mic_user(&p, OWN),
            Some(MicUser { app: Some("Weird".into()), pid: None, id: None })
        );
    }
}
