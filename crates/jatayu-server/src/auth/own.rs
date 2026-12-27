//! A person's own devices: listing them, removing one, signing the others
//! out, and taking back what the others keep to open the vault.
//!
//! `user` is `None` on a personal server, where everything paired is the one
//! person's, and the person's id on a shared one. A row that is not theirs is
//! never listed, removed or changed, and an administrator's is nobody's.

use super::{Device, Registry, gone_with_children, lock};
use crate::web::session::Sessions;
use crate::wire::{DeviceKind, MyDevice};
use jatayu_core::id::UserId;
use jatayu_service::error::CommandResult;
use std::collections::HashSet;
use std::sync::{Arc, Weak};

fn theirs(device: &Device, user: Option<&UserId>) -> bool {
    !device.admin && device.user.as_ref() == user
}

fn reads(device: &Device) -> bool {
    device.scopes.iter().any(|scope| scope.reads_records())
}

fn kind(device: &Device) -> DeviceKind {
    if device.mcp {
        DeviceKind::Tool
    } else if device.parent.is_some() {
        DeviceKind::Keyboard
    } else if !reads(device) {
        DeviceKind::Collector
    } else if device.desktop {
        DeviceKind::Computer
    } else {
        DeviceKind::Device
    }
}

impl Registry {
    /// Everything on `user`'s list, `current` marked as the one asking.
    pub fn my_devices(&self, user: Option<&UserId>, current: Option<&str>) -> Vec<MyDevice> {
        let now = jiff::Timestamp::now();
        lock(&self.devices)
            .iter()
            .filter(|d| theirs(d, user))
            .map(|d| MyDevice {
                id: d.id.clone(),
                name: d.name.clone(),
                kind: kind(d),
                created: d.created,
                last_seen: d.last_seen,
                expired: d.expired(now),
                current: current == Some(d.id.as_str()),
            })
            .collect()
    }

    /// Remove `id`, and the keyboard it set up, if it is `user`'s. `false`
    /// when there is no such device of theirs.
    pub fn remove_own(&self, user: Option<&UserId>, id: &str) -> CommandResult<bool> {
        let mut devices = lock(&self.devices);
        if !devices.iter().any(|d| d.id == id && theirs(d, user)) {
            return Ok(false);
        }
        let gone = gone_with_children(&devices, id);
        self.drop_rows(&mut devices, &gone)?;
        Ok(true)
    }

    /// Remove every other device of `user`'s that can read the vault, each
    /// with its keyboard, and end their browsers' sessions (kept under
    /// `browsers_of`). `keep` is the one asking -- a device's id or a browser
    /// session's -- and stays, with its own keyboard. Tokens for AI tools and
    /// the ones that only add records are not signed in, and stay too.
    ///
    /// Answers how many devices and browsers were signed out.
    pub fn sign_out_others(
        &self,
        user: Option<&UserId>,
        keep: Option<&str>,
        browsers_of: &UserId,
    ) -> CommandResult<usize> {
        let mut count;
        {
            let mut devices = lock(&self.devices);
            let kept = keep.map(|id| gone_with_children(&devices, id)).unwrap_or_default();
            let others: Vec<String> = devices
                .iter()
                .filter(|d| theirs(d, user) && !d.mcp && d.parent.is_none() && reads(d))
                .filter(|d| !kept.contains(&d.id))
                .map(|d| d.id.clone())
                .collect();
            count = others.len();
            if !others.is_empty() {
                let gone: HashSet<String> =
                    others.iter().flat_map(|id| gone_with_children(&devices, id)).collect();
                self.drop_rows(&mut devices, &gone)?;
            }
        }
        // A browser has no row: its session is what is ended. The caller id
        // of one is the session's, with its tab's name after a dot.
        let keep = keep.map(|id| id.split('.').next().unwrap_or(id));
        for sessions in self.browser_sessions() {
            count += sessions.close_others(browsers_of, keep);
        }
        Ok(count)
    }

    /// Take away what every device of `user`'s but `keep` keeps to open the
    /// vault after a restart, so that each asks for the password once.
    pub fn clear_other_unlocks(
        &self,
        user: Option<&UserId>,
        keep: Option<&str>,
    ) -> CommandResult<()> {
        let mut devices = lock(&self.devices);
        let mut cleared = false;
        for device in devices.iter_mut() {
            if theirs(device, user) && Some(device.id.as_str()) != keep {
                cleared |= device.unlock.take().is_some();
            }
        }
        if cleared {
            self.save_locked(&devices)?;
        }
        Ok(())
    }

    /// Remember where the browsers signed in to this list's vaults are held,
    /// so that signing the others out reaches them too, whichever listener
    /// is asked.
    pub(crate) fn watch_sessions(&self, sessions: &Arc<Sessions>) {
        let mut held = lock(&self.browsers);
        held.retain(|s| s.strong_count() > 0);
        if !held.iter().any(|s| std::ptr::eq(s.as_ptr(), Arc::as_ptr(sessions))) {
            held.push(Arc::downgrade(sessions));
        }
    }

    fn browser_sessions(&self) -> Vec<Arc<Sessions>> {
        lock(&self.browsers).iter().filter_map(Weak::upgrade).collect()
    }

    /// Take `gone` off the list and write it, with the caller's guard still
    /// held, so nothing writes an older list over this one.
    fn drop_rows(&self, devices: &mut Vec<Device>, gone: &HashSet<String>) -> CommandResult<()> {
        devices.retain(|d| !gone.contains(&d.id));
        {
            let mut proofs = lock(&self.proofs);
            for id in gone {
                proofs.remove(id);
            }
        }
        self.save_locked(devices)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jatayu_service::ctx::Scope;

    fn registry() -> (Arc<Registry>, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let registry = Arc::new(Registry::open(dir.path().join("devices.json")).unwrap());
        (registry, dir)
    }

    fn wrap() -> jatayu_core::DeviceWrap {
        jatayu_core::DeviceWrap {
            wrapped: "00aa11bb22cc33dd44ee55ff".to_string(),
            vault_id: uuid::Uuid::now_v7(),
        }
    }

    fn person(n: u128) -> UserId {
        UserId(uuid::Uuid::from_u128(n))
    }

    #[test]
    fn a_person_neither_sees_nor_removes_anothers_device() {
        let (registry, _dir) = registry();
        let (ada, bob) = (person(1), person(2));
        let (_, mine) = registry.issue_for(&ada, "Phone", vec![Scope::All], false).unwrap();
        let (_, his) = registry.issue_for(&bob, "Phone", vec![Scope::All], false).unwrap();
        registry.issue_admin("Operator").unwrap();

        let listed = registry.my_devices(Some(&ada), Some(&mine));
        assert_eq!(listed.len(), 1);
        assert!(listed[0].id == mine && listed[0].current);
        assert!(registry.my_devices(None, None).is_empty(), "nobody's list is nobody's");

        assert!(!registry.remove_own(Some(&ada), &his).unwrap());
        assert!(!registry.remove_own(None, &his).unwrap());
        assert!(registry.holds(&his));
        assert!(registry.remove_own(Some(&ada), &mine).unwrap());
        assert!(!registry.holds(&mine));
    }

    #[test]
    fn signing_the_others_out_keeps_the_one_asking_its_keyboard_and_what_only_adds() {
        let (registry, _dir) = registry();
        let (_, asking) = registry.issue("Phone", vec![Scope::All], false).unwrap();
        let (_, keyboard) = registry.issue_keyboard_token(&asking, None).unwrap();
        let (_, other) = registry.issue("Laptop", vec![Scope::All], false).unwrap();
        let (_, others_keyboard) = registry.issue_keyboard_token(&other, None).unwrap();
        let (_, tool) = registry.issue("MCP client", vec![Scope::All], true).unwrap();
        let (_, collector) = registry.issue("Firefox", vec![Scope::Heartbeats], false).unwrap();

        let nobody = person(0);
        assert_eq!(registry.sign_out_others(None, Some(&asking), &nobody).unwrap(), 1);
        for kept in [&asking, &keyboard, &tool, &collector] {
            assert!(registry.holds(kept));
        }
        assert!(!registry.holds(&other));
        assert!(!registry.holds(&others_keyboard));
    }

    #[test]
    fn a_browser_asking_keeps_its_session_and_the_others_end() {
        let (registry, _dir) = registry();
        let ada = person(1);
        let sessions = Arc::new(Sessions::for_users());
        registry.watch_sessions(&sessions);
        registry.watch_sessions(&sessions);
        let here = std::net::IpAddr::from([100, 64, 0, 1]);
        let vault = std::path::Path::new("/vaults/ada");
        let asking = sessions.open(&ada, here, vault);
        let other = sessions.open(&ada, here, vault);
        let (_, phone) = registry.issue_for(&ada, "Phone", vec![Scope::All], false).unwrap();

        let caller = format!("{}.tab1", asking.id);
        assert_eq!(registry.sign_out_others(Some(&ada), Some(&caller), &ada).unwrap(), 2);
        assert!(sessions.by_id(&asking.id).is_some());
        assert!(sessions.by_id(&other.id).is_none());
        assert!(!registry.holds(&phone));
    }

    #[test]
    fn only_the_other_devices_lose_what_opens_the_vault() {
        let (registry, _dir) = registry();
        let (ada, bob) = (person(1), person(2));
        let (_, asking) = registry.issue_for(&ada, "Phone", vec![Scope::All], false).unwrap();
        let (_, other) = registry.issue_for(&ada, "Laptop", vec![Scope::All], false).unwrap();
        let (_, bobs) = registry.issue_for(&bob, "Phone", vec![Scope::All], false).unwrap();
        for id in [&asking, &other, &bobs] {
            assert!(registry.set_unlock(id, wrap()).unwrap());
        }

        registry.clear_other_unlocks(Some(&ada), Some(&asking)).unwrap();
        assert!(registry.unlock_of(&asking).is_some());
        assert!(registry.unlock_of(&other).is_none());
        assert!(registry.unlock_of(&bobs).is_some());
    }
}
