//! Capture and restore for `crate::trash::agent`'s payloads. See the parent
//! module's contract.

use super::TrashPayload;
use crate::agent::skill_library;
use crate::error::Result;
use crate::trash::agent::{TrashedConversation, TrashedMemory, TrashedRoutine, TrashedSkill};
use crate::vault::Vault;

impl TrashPayload for TrashedMemory {
    /// Written straight back rather than through `save_memory`: that trims
    /// its group to a ceiling, and putting one memory back must not delete
    /// another.
    fn restore(self, vault: &Vault) -> Result<()> {
        vault.writable()?;
        self.memory.validate()?;
        vault.with_agent(|a| a.put_memory(&self.memory))?;
        vault.wrote(crate::record::RecordKind::Memory, self.memory.id);
        Ok(())
    }
}

impl TrashPayload for TrashedSkill {
    /// A copy of a ready-made skill, from when one could be deleted, comes
    /// back under the id that skill has everywhere now, which a plan may have
    /// named since. If the vault has saved another copy meanwhile, it comes
    /// back as the person's own, under a name that tells the two apart.
    fn restore(self, vault: &Vault) -> Result<()> {
        let mut skill = self.skill;
        if let Some(shipped) = skill_library::shipped_as(&skill) {
            if shipped.added(&vault.saved_skills()?).is_some() {
                skill.from_library = None;
                skill.name = format!("{} (restored)", skill.name);
            } else {
                skill.id = shipped.id();
            }
        }
        vault.save_skill(&skill)
    }
}

impl TrashPayload for TrashedRoutine {
    fn restore(self, vault: &Vault) -> Result<()> {
        vault.restore_routine(&self.routine)
    }
}

impl TrashPayload for TrashedConversation {
    fn restore(self, vault: &Vault) -> Result<()> {
        vault.save_conversation(&self.conversation)?;
        // Writing the messages re-tracks the files they held, which the
        // delete let go of.
        vault.save_messages(&self.messages)
    }
}
