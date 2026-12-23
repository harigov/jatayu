//! Who each card belongs to, and what its owner is told: of a press, and of
//! the vault locking.
//!
//! Both are exhaustive matches, so that a new owner does not compile until it
//! has said what a press means and what a lock does to its cards. A card that
//! shows what the vault holds must not stay up when the vault locks.

use tauri::AppHandle;

use super::Owner;

/// Every variant given, in an array. One left out does not compile.
macro_rules! every_owner {
    ($($owner:ident),*) => {{
        const _: fn(Owner) = |owner| match owner {
            $(Owner::$owner => {})*
        };
        [$(Owner::$owner),*]
    }};
}

impl Owner {
    /// Every owner there is, in the order they are told the vault has locked.
    pub const ALL: [Owner; 7] =
        every_owner!(Meeting, VoiceTyping, Talk, Mail, Notes, Recording, Ask);

    /// A press on this owner's card `id`. See [`super::on_action`].
    pub(super) fn pressed(
        self,
        app: &AppHandle,
        id: &str,
        action: &str,
        copied: bool,
        text: Option<String>,
    ) {
        match self {
            Owner::Meeting => crate::offers::on_panel_action(app, id, action),
            Owner::VoiceTyping => crate::voicetyping::on_panel_action(app, action, copied),
            Owner::Talk => crate::talk::on_panel_action(app, action, text),
            Owner::Mail => crate::mailcard::on_panel_action(app, id, action, text),
            Owner::Notes => crate::notescard::on_panel_action(app, id, action, text),
            Owner::Recording => crate::recordcard::on_panel_action(app, id, action, text),
            Owner::Ask => crate::askcard::on_panel_action(app, id, action, text),
        }
    }

    /// The vault locked: this owner takes down whatever it has that shows
    /// what the vault holds.
    pub(crate) fn locked(self, app: &AppHandle) {
        match self {
            // And the recording's card, whose notes and answers are the
            // meeting's words too.
            Owner::Meeting => crate::offers::on_locked(app),
            Owner::Mail => crate::mailcard::on_locked(app),
            Owner::Notes => crate::notescard::on_locked(app),
            Owner::Ask => crate::askcard::on_locked(app),
            // Words on their way into another application, not the vault's.
            Owner::VoiceTyping => {}
            // The conversation ends with the lock: `crate::talk::on_lock_state`,
            // which is told of an unlock as well.
            Owner::Talk => {}
            // Told by `Meeting`, above.
            Owner::Recording => {}
        }
    }
}
