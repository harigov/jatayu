//! Connectors: what turns somebody else's format into a [`HealthBatch`].
//!
//! Every connector is a pure reader -- bytes in, a batch out -- so each is
//! tested on fixtures without a vault, and the vault has exactly one way in
//! (`Vault::ingest_health`) whatever the data came through.
//!
//! These are the application's own ways in. A source from anywhere else
//! (FreeStyle Libre, and Oura, Withings, Dexcom after it) is not here: it is
//! a `jatayu-source-*` crate written to the `jatayu-sources` contract, with
//! its readers inside it, and `jatayu-service`'s `health::connectors` files
//! what it sends.
//!
//! [`HealthBatch`]: super::HealthBatch

pub mod apple;
pub mod fhir;
pub mod phone;
pub(crate) mod shared;
