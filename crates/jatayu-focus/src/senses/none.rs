//! Phones, which have one application in front and no window to go to.

use super::{Field, Open, Senses, Word};
use crate::{Error, Result};

struct Nothing;

pub(super) fn here() -> bool {
    false
}

pub(super) fn senses(_key: Word) -> Box<dyn Senses> {
    Box::new(Nothing)
}

fn nothing<T>() -> Result<T> {
    Err(Error::Unavailable("There are no windows on this device.".into()))
}

impl Senses for Nothing {
    fn windows(&mut self) -> Result<Vec<Open>> {
        nothing()
    }

    fn raise(&mut self, _id: &str) -> Result<()> {
        nothing()
    }

    fn field(&mut self) -> Result<Field> {
        Ok(Field::Unknown)
    }
}
