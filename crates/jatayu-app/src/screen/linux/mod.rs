//! The screen and the hand on it, on Linux.
//!
//! Wayland lets no application look at other windows or press keys in them,
//! on purpose, and leaves two doors: the ScreenCast portal, which the person
//! answers once and which then hands over a PipeWire stream per monitor, and
//! the RemoteDesktop portal, which does the same for the mouse and keyboard.
//! [`session`] holds those sessions and their restore tokens, [`capture`]
//! turns a stream into one picture, and [`a11y`] reads and presses the named
//! controls of the window in front over AT-SPI, which needs neither portal.
//!
//! Looking and controlling are separate sessions, so that "what is on my
//! screen?" asks only for what it needs, and the desktop's "being controlled"
//! mark is on only while the hand is.

mod a11y;
mod capture;
mod session;

pub(super) use a11y::{front, front_app, press};
pub(super) use session::Hand;

/// Whether a keyboard is sure to have a key for `c`. The portal is told which
/// character to type and the desktop finds the key for it; one that is on no
/// key of the layout in use is dropped, and nothing says so.
pub(super) fn has_key(c: char) -> bool {
    c.is_ascii()
}

/// What can be done here: both, whenever there is a session bus to ask the
/// portals on. Whether the person agrees is found out when asking.
pub(super) fn abilities() -> (bool, bool) {
    let bus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty())
        || std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| std::path::Path::new(&dir).join("bus").exists());
    (bus, bus)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use jatayu_service::desk::screen::{Control, MouseButton};

    use super::{Hand, front, front_app, press};

    /// The real portals, a real picture and real key presses -- so only where
    /// `JATAYU_SCREEN_TEST` names a directory for the pictures, which nobody
    /// sets on a desktop they are using. Run it in a headless GNOME with a
    /// text editor in front; see `docs/plans/screen.md`.
    #[tokio::test]
    #[ignore = "uses the mouse and keyboard of the desktop it runs in"]
    async fn a_real_desktop_is_seen_and_used() {
        let Some(dir) = std::env::var_os("JATAYU_SCREEN_TEST").map(std::path::PathBuf::from) else {
            return;
        };
        let mut hand = Hand::default();
        let save = |shots: &[crate::screen::Shot], name: &str| {
            assert!(!shots.is_empty(), "no monitor was pictured");
            for (i, shot) in shots.iter().enumerate() {
                eprintln!("{name} {i}: {:?} {:?}", shot.place, shot.image.dimensions());
                let rgb = image::DynamicImage::ImageRgba8(shot.image.clone()).into_rgb8();
                rgb.save(dir.join(format!("{name}-{i}.jpg"))).unwrap();
            }
        };
        let shots = hand.shots().await.expect("the screen is seen");
        save(&shots, "looked");
        let middle = (shots[0].place.width / 2.0, shots[0].place.height / 2.0);
        let before = front().await;
        eprintln!("front: {before:?}");

        eprintln!("asked: {}", hand.take().await.expect("the mouse and keyboard are handed over"));
        hand.move_to(middle.0, middle.1).await.unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        hand.button(MouseButton::Left, true).await.unwrap();
        hand.button(MouseButton::Left, false).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        for c in "Hello there, ok?".chars() {
            hand.character(c).await.unwrap();
            tokio::time::sleep(Duration::from_millis(4)).await;
        }
        // Its own typing is not taken for the person's, however soon after.
        let typed = std::time::Instant::now();
        for _ in 0..5 {
            tokio::time::sleep(Duration::from_millis(150)).await;
            assert!(!crate::screen::touched(typed).await);
        }
        assert_eq!(front_app().await, before.app);
        save(&hand.shots().await.expect("seen while it is used"), "typed");

        for (key, down) in [("ctrl", true), ("a", true), ("a", false), ("ctrl", false)] {
            hand.key(key, down).await.unwrap();
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        hand.wheel(3, 0).await.unwrap();
        tokio::time::sleep(Duration::from_millis(800)).await;
        save(&hand.shots().await.unwrap(), "selected");
        if let Some(name) = std::env::var_os("JATAYU_SCREEN_PRESS") {
            let name = name.to_string_lossy().into_owned();
            let role = before.controls.iter().find(|c| c.name == name).map(|c| c.role.clone());
            let control = Control { name, role: role.expect("it is listed") };
            eprintln!("press: {:?}", press(control).await);
            tokio::time::sleep(Duration::from_millis(800)).await;
            save(&hand.shots().await.unwrap(), "pressed");
        }
        hand.let_go().await;

        // The second time nobody is asked.
        let mut again = Hand::default();
        eprintln!("asked again: {}", again.take().await.unwrap());
        again.let_go().await;
    }
}
