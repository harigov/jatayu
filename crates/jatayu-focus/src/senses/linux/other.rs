//! Sway, Hyprland, X11 and the rest: the window in front is known, by its
//! application, and that is all. Enough to stop when another comes forward.

use super::super::{Field, Open, Rect, Senses};
use crate::{Error, Result, Watcher};

pub(super) struct Front {
    watcher: Option<Box<dyn Watcher>>,
}

impl Front {
    pub(super) fn new() -> Self {
        Self { watcher: None }
    }
}

impl Senses for Front {
    fn windows(&mut self) -> Result<Vec<Open>> {
        // On the thread that asks, since making one may take a moment.
        let watcher = self.watcher.get_or_insert_with(crate::detect);
        let front = watcher.focused()?;
        Ok(front
            .into_iter()
            .map(|window| Open {
                // Its windows cannot be told apart, so they pass for one.
                id: window.app_id.clone(),
                name: if window.name.is_empty() { window.app_id.clone() } else { window.name },
                app_id: window.app_id,
                title: window.title,
                at: Rect::default(),
                front: true,
            })
            .collect())
    }

    fn raise(&mut self, _id: &str) -> Result<()> {
        Err(Error::Unavailable("Windows can’t be switched by name on this desktop yet.".into()))
    }

    fn field(&mut self) -> Result<Field> {
        Ok(Field::Unknown)
    }
}
