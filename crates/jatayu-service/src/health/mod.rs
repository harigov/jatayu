//! Health's service side: what needs the network, the models, a background
//! task or the clock -- everything the vault cannot do from inside a lock.
//!
//! - [`import`]: an Apple Health `export.zip` read on a thread of its own,
//!   with progress and cancel.
//! - [`reminders`]: dose reminders and quiet-source notices, swept by the
//!   scheduler every minute.
//! - [`food`]: food search and barcode lookup (USDA FoodData Central, Open
//!   Food Facts).
//! - [`extract`]: lab results read out of a clinical document by the large
//!   model.
//! - [`meal`]: a meal worked out from words, a photo or both.
//! - [`photo`]: what the readers of photographs share.
//! - [`body`]: a body check-in estimated from progress photos by the medium model.
//! - [`brief`]: a visit summary written by the large model from the vault's
//!   own numbers.
//! - [`connectors`]: the contract every connector meets (FreeStyle Libre,
//!   LibreView, and one day plugins), the registry of them, and the one loop
//!   that fetches every fetched one.

pub mod body;
pub mod brief;
pub mod connectors;
pub mod extract;
pub mod food;
pub mod import;
pub mod label;
pub mod meal;
pub mod photo;
pub mod reminders;
