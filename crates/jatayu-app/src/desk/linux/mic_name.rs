//! Which microphone the default source is, from PipeWire's `wpctl` or
//! PulseAudio's `pactl` (see [`super::volume`], which uses the same two).
//!
//! The audio library only says "default", so the sound server is asked what
//! that is: the node's description, or else its nick.

use std::process::Command;
use std::time::{Duration, Instant};

/// How long the whole look-up gets, every question to either tool included.
const LOOK_UP_TIME: Duration = Duration::from_secs(2);

/// The default source's name, or `None` when neither tool can say.
/// Blocking.
pub(in crate::desk) fn default_source() -> Option<String> {
    let deadline = Instant::now() + LOOK_UP_TIME;
    look_up(|program, args| ask(program, args, deadline))
}

/// `wpctl`'s answer, or else `pactl`'s: a system can have `wpctl` installed
/// with PipeWire not the one looking after its sound. `ask` is what a tool
/// printed, or `None` when it is not there or failed.
fn look_up(ask: impl Fn(&str, &[&str]) -> Option<String>) -> Option<String> {
    ask("wpctl", &["inspect", "@DEFAULT_AUDIO_SOURCE@"])
        .and_then(|text| parse_wpctl(&text))
        .or_else(|| {
            let default = ask("pactl", &["get-default-source"])?;
            parse_pactl(default.trim(), &ask("pactl", &["list", "sources"])?)
        })
}

fn ask(program: &str, args: &[&str], deadline: Instant) -> Option<String> {
    let mut command = Command::new(program);
    // `pactl` translates the field names it prints. Only the messages are
    // put into English: the character set stays the person's, so a name with
    // an accent in it comes through.
    command.args(args).env_remove("LC_ALL").env("LC_MESSAGES", "C");
    let left = deadline.saturating_duration_since(Instant::now());
    match super::finish(command, program, left) {
        Ok(ran) if ran.success => Some(ran.stdout),
        Ok(ran) => {
            tracing::debug!(program, stderr = %ran.stderr.trim(), "could not name the microphone");
            None
        }
        Err(e) => {
            tracing::debug!(error = %e, "could not name the microphone");
            None
        }
    }
}

/// What is known of one source.
#[derive(Default)]
struct Source<'a> {
    node: &'a str,
    description: &'a str,
    nick: &'a str,
    /// The sound of an output, offered as an input: not a microphone.
    monitor: bool,
}

impl<'a> Source<'a> {
    /// Take a `key = "value"` property line, as both tools print them.
    /// `wpctl` marks some with a `*`.
    fn property(&mut self, line: &'a str) {
        let line = line.trim();
        let line = line.strip_prefix('*').unwrap_or(line);
        let Some((key, value)) = line.split_once(" = ") else { return };
        let value = value.trim();
        let value = value.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(value);
        match key.trim() {
            "node.name" => self.node = value,
            "node.description" => self.description = value,
            "node.nick" => self.nick = value,
            "device.class" => self.monitor |= value == "monitor",
            "media.class" => self.monitor |= value.starts_with("Audio/Sink"),
            _ => {}
        }
    }

    /// The name a person would know it by, if it is a microphone. A source of
    /// Jatayu's own making is a filter over one, not the microphone itself.
    fn name(&self) -> Option<String> {
        if self.monitor || self.node.ends_with(".monitor") || self.node.starts_with("jatayu") {
            return None;
        }
        [self.description, self.nick]
            .into_iter()
            .map(str::trim)
            .find(|name| !name.is_empty() && *name != "(null)")
            .map(str::to_string)
    }
}

/// `wpctl inspect` of one node.
fn parse_wpctl(text: &str) -> Option<String> {
    let mut source = Source::default();
    text.lines().for_each(|line| source.property(line));
    source.name()
}

/// `pactl list sources`, for the one called `default`.
fn parse_pactl(default: &str, list: &str) -> Option<String> {
    if default.is_empty() {
        return None;
    }
    for block in list.split("Source #") {
        let mut source = Source::default();
        for line in block.lines() {
            let trimmed = line.trim();
            if let Some(node) = trimmed.strip_prefix("Name: ") {
                source.node = node.trim();
            } else if let Some(description) = trimmed.strip_prefix("Description: ") {
                source.description = description.trim();
            } else {
                source.property(line);
            }
        }
        if source.node == default {
            return source.name();
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const USB_HEADSET: &str = r#"id 71, type PipeWire:Interface:Node
    alsa.card = "2"
    device.api = "alsa"
    device.class = "sound"
  * media.class = "Audio/Source"
  * node.description = "Jabra Evolve2 65 Mono"
  * node.name = "alsa_input.usb-0b0e_Jabra_Evolve2_65-00.mono-fallback"
  * node.nick = "Jabra Evolve2 65"
"#;

    const BLUETOOTH: &str = r#"id 88, type PipeWire:Interface:Node
    api.bluez5.address = "00:11:22:33:44:55"
  * media.class = "Audio/Source"
  * node.description = "Sam's AirPods Pro"
  * node.name = "bluez_input.00:11:22:33:44:55"
"#;

    const BUILT_IN: &str = r#"id 52, type PipeWire:Interface:Node
  * media.class = "Audio/Source"
  * node.name = "alsa_input.pci-0000_00_1f.3.analog-stereo"
  * node.nick = "ALC287 Analog"
"#;

    const OURS: &str = r#"id 90, type PipeWire:Interface:Node
  * media.class = "Audio/Source/Virtual"
  * node.description = "Jatayu filtered microphone"
  * node.name = "jatayu.filtered-mic"
"#;

    #[test]
    fn wpctl_gives_the_description_or_else_the_nick() {
        assert_eq!(parse_wpctl(USB_HEADSET).as_deref(), Some("Jabra Evolve2 65 Mono"));
        assert_eq!(parse_wpctl(BLUETOOTH).as_deref(), Some("Sam's AirPods Pro"));
        assert_eq!(parse_wpctl(BUILT_IN).as_deref(), Some("ALC287 Analog"));
    }

    #[test]
    fn a_source_that_is_not_a_microphone_is_not_named() {
        assert_eq!(parse_wpctl(OURS), None);
        let sink = "  * media.class = \"Audio/Sink\"\n  * node.description = \"Speakers\"\n";
        assert_eq!(parse_wpctl(sink), None);
        assert_eq!(parse_wpctl("Object '@DEFAULT_AUDIO_SOURCE@' not found"), None);
        assert_eq!(parse_wpctl(""), None);
    }

    const PACTL: &str = "Source #50\n\
        \tState: SUSPENDED\n\
        \tName: alsa_output.pci-0000_00_1f.3.analog-stereo.monitor\n\
        \tDescription: Monitor of Built-in Audio Analog Stereo\n\
        \tProperties:\n\
        \t\tdevice.class = \"monitor\"\n\
        Source #51\n\
        \tName: alsa_input.pci-0000_00_1f.3.analog-stereo\n\
        \tDescription: Built-in Audio Analog Stereo\n\
        \tProperties:\n\
        \t\tdevice.class = \"sound\"\n\
        \t\tnode.nick = \"ALC287 Analog\"\n\
        Source #52\n\
        \tName: bluez_input.00_11_22_33_44_55.0\n\
        \tDescription: (null)\n\
        \tProperties:\n\
        \t\tnode.nick = \"WH-1000XM5\"\n";

    #[test]
    fn pactl_is_asked_when_wpctl_cannot_say() {
        let pactl = |args: &[&str]| match args {
            ["get-default-source"] => Some("bluez_input.00_11_22_33_44_55.0\n".to_string()),
            _ => Some(PACTL.to_string()),
        };
        // Not there or failed, then there but naming nothing.
        for wpctl in [None, Some(""), Some(OURS)] {
            let name = look_up(|program, args| match program {
                "wpctl" => wpctl.map(str::to_string),
                _ => pactl(args),
            });
            assert_eq!(name.as_deref(), Some("WH-1000XM5"), "{wpctl:?}");
        }
        assert_eq!(look_up(|_, _| None), None);
    }

    #[test]
    fn pactl_is_left_alone_when_wpctl_names_the_microphone() {
        let name = look_up(|program, _| {
            assert_eq!(program, "wpctl");
            Some(USB_HEADSET.to_string())
        });
        assert_eq!(name.as_deref(), Some("Jabra Evolve2 65 Mono"));
    }

    #[test]
    fn pactl_names_the_default_source_and_no_other() {
        let of = |default| parse_pactl(default, PACTL);
        assert_eq!(
            of("alsa_input.pci-0000_00_1f.3.analog-stereo").as_deref(),
            Some("Built-in Audio Analog Stereo")
        );
        assert_eq!(of("bluez_input.00_11_22_33_44_55.0").as_deref(), Some("WH-1000XM5"));
        assert_eq!(of("alsa_output.pci-0000_00_1f.3.analog-stereo.monitor"), None);
        assert_eq!(of("alsa_input.unplugged"), None);
        assert_eq!(of(""), None);
        assert_eq!(parse_pactl("x", "Connection failure: Connection refused"), None);
    }
}
