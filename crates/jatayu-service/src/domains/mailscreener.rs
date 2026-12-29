//! The Screener's commands: its settings, its waiting senders, and the
//! person's decision about one of them.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use jatayu_core::id::{AccountId, ThreadId};
use jatayu_core::mail::screener::{
    SenderKey, Verdict, WaitReason, mailbox_key, organisation, organisation_with,
};
use jatayu_core::mail::{MailSorting, OpKind, Origin, Screener, Thread};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::command;
use crate::ctx::Ctx;
use crate::error::{CommandError, CommandResult, codes};
use crate::events::{Change, Kind, Op};
use crate::mail::address::own_mailboxes;
use crate::mail::screener::{forget_waiting, held_matching, newest_other_sender, record_decision};
use crate::service::{Service, blocking};

use super::Nothing;

/// The most held subjects a waiting card shows.
const WAITING_THREADS: usize = 3;
/// How long a Keep decision lasts.
const KEEP_DAYS: i64 = 180;

/// What `screener` answers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenerView {
    pub on: bool,
    pub let_urgent_through: bool,
    pub public_domains: PublicDomainsView,
    pub waiting: Vec<WaitingView>,
    /// Who the person blocked, the latest first.
    pub blocked: Vec<BlockedView>,
}

/// One standing block.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockedView {
    pub kind: BlockedKind,
    /// The address or the domain, as `unblock_senders` takes it back.
    pub value: String,
    pub at: Timestamp,
    /// Marked as spam: their mail goes to Spam rather than Trash.
    pub spam: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BlockedKind {
    Address,
    Domain,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PublicDomainsView {
    /// The built-in list, for the settings pane to show; a country-wide
    /// provider is written `brand.*`.
    pub built_in: Vec<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingView {
    pub account: AccountId,
    pub email: String,
    pub name: Option<String>,
    pub organisation: Option<String>,
    pub reason: WaitReason,
    pub since: Timestamp,
    pub let_through: bool,
    pub threads: Vec<WaitingThread>,
    pub count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingThread {
    pub id: ThreadId,
    pub subject: String,
    pub snippet: String,
    pub date: Timestamp,
}

/// Build the view `screener` answers, joining each waiting sender with their
/// held threads.
fn view(vault: &jatayu_core::Vault) -> CommandResult<ScreenerView> {
    let screener = vault.screener()?;
    let held = vault.screener_held(None)?;
    let accounts: HashSet<AccountId> = held.iter().map(|h| h.account).collect();
    let own_by_account: HashMap<AccountId, HashSet<String>> = accounts
        .into_iter()
        .filter_map(|account| vault.account(account).ok().map(|a| (account, own_mailboxes(&a))))
        .collect();

    // (account, sender mailbox key) -> every held thread of theirs.
    let mut by_sender: HashMap<(AccountId, String), Vec<WaitingThread>> = HashMap::new();
    for row in &held {
        let Ok((thread, messages)) = vault.thread(row.thread) else { continue };
        let Some(own) = own_by_account.get(&row.account) else { continue };
        let Some(sender) = newest_other_sender(&messages, own) else { continue };
        let key = (row.account, mailbox_key(&sender));
        by_sender.entry(key).or_default().push(waiting_thread(&thread));
    }
    let mut waiting: Vec<WaitingView> = screener
        .undecided(Timestamp::now())
        .map(|entry| {
            let key = (entry.account, mailbox_key(&entry.email));
            let mut threads = by_sender.remove(&key).unwrap_or_default();
            threads.sort_by(|a, b| b.date.cmp(&a.date).then(a.id.cmp(&b.id)));
            let count = u32::try_from(threads.len()).unwrap_or(u32::MAX);
            threads.truncate(WAITING_THREADS);
            WaitingView {
                account: entry.account,
                email: entry.email.clone(),
                name: entry.name.clone(),
                organisation: organisation(&entry.email, &screener),
                reason: entry.reason.clone(),
                since: entry.since,
                let_through: entry.let_through,
                threads,
                count,
            }
        })
        .collect();
    waiting.sort_by(|a, b| {
        b.since.cmp(&a.since).then_with(|| a.email.cmp(&b.email)).then(a.account.cmp(&b.account))
    });
    let mut blocked: Vec<BlockedView> = screener
        .blocked()
        .into_iter()
        .map(|d| {
            let (kind, value) = match &d.key {
                SenderKey::Address(address) => (BlockedKind::Address, address),
                SenderKey::Organisation(domain) => (BlockedKind::Domain, domain),
            };
            BlockedView { kind, value: value.clone(), at: d.at, spam: d.spam }
        })
        .collect();
    blocked.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.value.cmp(&b.value)));
    Ok(ScreenerView {
        on: screener.on,
        let_urgent_through: screener.let_urgent_through,
        public_domains: PublicDomainsView {
            built_in: jatayu_core::meeting::brief::built_in_public_providers(),
            added: screener.public_domains_added,
            removed: screener.public_domains_removed,
        },
        waiting,
        blocked,
    })
}

fn waiting_thread(thread: &Thread) -> WaitingThread {
    WaitingThread {
        id: thread.id,
        subject: thread.subject.clone(),
        snippet: thread.snippet.clone(),
        date: thread.last_date,
    }
}

async fn screener(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<ScreenerView> {
    let vault = svc.require()?;
    blocking(move || view(&vault)).await
}

async fn screener_count(svc: Arc<Service>, _ctx: Ctx, _args: Nothing) -> CommandResult<u32> {
    let vault = svc.require()?;
    blocking(move || {
        let screener = vault.screener()?;
        Ok(u32::try_from(screener.undecided(Timestamp::now()).count()).unwrap_or(u32::MAX))
    })
    .await
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetScreenerArgs {
    #[serde(default)]
    pub on: Option<bool>,
    #[serde(default)]
    pub let_urgent_through: Option<bool>,
    #[serde(default)]
    pub public_domains_added: Option<Vec<String>>,
    #[serde(default)]
    pub public_domains_removed: Option<Vec<String>>,
}

/// The most domains either public-domain correction list keeps.
const MAX_DOMAINS: usize = 500;
/// The longest a domain name can be.
const MAX_DOMAIN_LEN: usize = 253;

fn clean_domains(domains: Vec<String>) -> CommandResult<Vec<String>> {
    let mut out = Vec::new();
    for domain in domains {
        let domain = domain.trim().trim_end_matches('.').to_lowercase();
        if domain.is_empty() || out.contains(&domain) {
            continue;
        }
        if domain.len() > MAX_DOMAIN_LEN || domain.chars().any(char::is_whitespace) {
            return Err(CommandError::new(codes::INVALID, "that is not a mail domain"));
        }
        out.push(domain);
    }
    if out.len() > MAX_DOMAINS {
        return Err(CommandError::new(
            codes::INVALID,
            format!("keep at most {MAX_DOMAINS} domains in a list"),
        ));
    }
    Ok(out)
}

async fn set_screener(svc: Arc<Service>, _ctx: Ctx, args: SetScreenerArgs) -> CommandResult<()> {
    let added = args.public_domains_added.map(clean_domains).transpose()?;
    let removed = args.public_domains_removed.map(clean_domains).transpose()?;
    let vault = svc.require()?;
    let now = svc.now();
    blocking(move || {
        vault.update_screener(|screener| {
            if let Some(on) = args.on {
                if on && !screener.on {
                    screener.since = Some(now);
                }
                screener.on = on;
            }
            if let Some(let_urgent) = args.let_urgent_through {
                screener.let_urgent_through = let_urgent;
            }
            if let Some(added) = added {
                screener.public_domains_added = added;
            }
            if let Some(removed) = removed {
                screener.public_domains_removed = removed;
            }
        })?;
        Ok(())
    })
    .await
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScreenVerdict {
    Allow,
    AllowOrganisation,
    Block,
    Keep,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenSenderArgs {
    pub account: AccountId,
    pub email: String,
    pub verdict: ScreenVerdict,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub remove_all: Option<bool>,
    #[serde(default)]
    pub unsubscribe: Option<bool>,
}

/// Decide what happens to one sender's held mail and their future mail.
async fn screen_sender(svc: Arc<Service>, _ctx: Ctx, args: ScreenSenderArgs) -> CommandResult<()> {
    apply_screen_sender(svc, args).await
}

/// The work `screen_sender` does, shared by the command above and the
/// assistant's tool through [`ToolMailScreener`].
async fn apply_screen_sender(svc: Arc<Service>, args: ScreenSenderArgs) -> CommandResult<()> {
    let email = args.email.trim().to_lowercase();
    if email.is_empty() || !email.contains('@') {
        return Err(CommandError::new(codes::INVALID, "name a sender’s email address"));
    }
    let vault = svc.require()?;
    let now = svc.now();
    blocking({
        let (vault, account) = (vault.clone(), args.account);
        move || Ok(vault.account(account)?)
    })
    .await?;
    let screener = blocking({
        let vault = vault.clone();
        move || Ok(vault.screener()?)
    })
    .await?;
    let org = organisation(&email, &screener);
    let key = match args.verdict {
        ScreenVerdict::AllowOrganisation => {
            let Some(org) = org.clone() else {
                return Err(CommandError::new(
                    codes::INVALID,
                    "that address belongs to a public mail domain, which has no organization",
                ));
            };
            SenderKey::Organisation(org)
        }
        ScreenVerdict::Allow | ScreenVerdict::Block | ScreenVerdict::Keep => {
            SenderKey::Address(mailbox_key(&email))
        }
    };
    let chosen = match &args.category {
        Some(id) => {
            let id = id.clone();
            let vault = vault.clone();
            let sorting: MailSorting = blocking(move || Ok(vault.mail_sorting()?)).await?;
            Some(sorting.by_id(&id).cloned().ok_or_else(|| {
                CommandError::new(codes::INVALID, format!("no category called {id:?}"))
            })?)
        }
        None => None,
    };

    let by_org = args.verdict == ScreenVerdict::AllowOrganisation;
    let held_threads = {
        let (vault, screener, email) = (vault.clone(), screener.clone(), email.clone());
        let account = args.account;
        blocking(move || Ok(held_matching(&vault, account, &email, by_org, &screener)?)).await?
    };

    let mut affected: Vec<ThreadId> = Vec::new();
    let mut trashed: Vec<ThreadId> = Vec::new();
    let mut filed_senders: Vec<String> = Vec::new();
    match args.verdict {
        ScreenVerdict::Allow | ScreenVerdict::AllowOrganisation => {
            record_decision(
                &vault,
                key.clone(),
                Verdict::Allow { category: args.category.clone() },
                now,
            )?;
            affected.extend(release_held(&vault, &held_threads).await?);
            if by_org {
                let vault2 = vault.clone();
                let org2 = org.clone();
                let account = args.account;
                let added = screener.public_domains_added.clone();
                let removed = screener.public_domains_removed.clone();
                blocking(move || {
                    vault2.update_screener(|screener| {
                        screener.waiting.retain(|w| {
                            w.account != account
                                || organisation_with(&w.email, &added, &removed).as_deref()
                                    != org2.as_deref()
                        });
                    })?;
                    Ok(())
                })
                .await?;
            } else {
                blocking({
                    let (vault, email) = (vault.clone(), email.clone());
                    let account = args.account;
                    move || Ok(forget_waiting(&vault, account, &email)?)
                })
                .await?;
            }
            if let Some(chosen) = chosen {
                filed_senders.push(email.clone());
                let account = args.account;
                for thread in &held_threads {
                    let (vault2, thread) = (vault.clone(), *thread);
                    let sender = blocking(move || {
                        let (_, messages) = vault2.thread(thread)?;
                        let own = own_mailboxes(&vault2.account(account)?);
                        Ok(newest_other_sender(&messages, &own))
                    })
                    .await?;
                    if let Some(sender) = sender
                        && !filed_senders.contains(&sender)
                    {
                        filed_senders.push(sender);
                    }
                }
                let (vault, account) = (vault.clone(), args.account);
                blocking(move || {
                    for sender in filed_senders {
                        vault.file_mail_sender(
                            account,
                            &sender,
                            chosen.treat_as,
                            Some(chosen.id.clone()),
                        )?;
                    }
                    Ok(())
                })
                .await?;
            }
        }
        ScreenVerdict::Block => {
            record_decision(&vault, key.clone(), Verdict::Block, now)?;
            blocking({
                let (vault, email) = (vault.clone(), email.clone());
                let account = args.account;
                move || Ok(forget_waiting(&vault, account, &email)?)
            })
            .await?;
            trashed.extend(held_threads.iter().copied());
            if args.remove_all.unwrap_or(false) {
                let value = svc
                    .call(
                        Ctx::local(),
                        "sender_mail",
                        json!({
                            "senders": [{ "account": args.account, "email": &email }],
                        }),
                    )
                    .await?;
                if let Some(threads) = value
                    .as_array()
                    .and_then(|list| list.first())
                    .and_then(|first| first.get("threads"))
                    .and_then(|threads| threads.as_array())
                {
                    for thread in threads {
                        if let Some(id) = thread.as_str().and_then(|s| s.parse::<ThreadId>().ok())
                            && !trashed.contains(&id)
                        {
                            trashed.push(id);
                        }
                    }
                }
            }
            if !trashed.is_empty() {
                let (vault, threads) = (vault.clone(), trashed.clone());
                blocking(move || {
                    vault.apply_thread_ops(&threads, OpKind::Trash, Origin::Person)?;
                    Ok(())
                })
                .await?;
                affected.extend(trashed.iter().copied());
            }
            if args.unsubscribe.unwrap_or(false) {
                let thread = held_threads.first().copied().or_else(|| trashed.first().copied());
                if let Some(thread) = thread {
                    let value = svc
                        .call(
                            Ctx::local(),
                            "unsubscribe",
                            json!({
                                "threads": [thread],
                                "senders": [&email],
                            }),
                        )
                        .await?;
                    let _ = value;
                }
            }
        }
        ScreenVerdict::Keep => {
            record_decision(
                &vault,
                key.clone(),
                Verdict::Keep { until: now + SignedDuration::from_hours(24 * KEEP_DAYS) },
                now,
            )?;
            // What was held while they waited comes back, as on Allow: the
            // card that listed it goes with the waiting entry.
            affected.extend(release_held(&vault, &held_threads).await?);
            blocking({
                let (vault, email) = (vault.clone(), email.clone());
                let account = args.account;
                move || Ok(forget_waiting(&vault, account, &email)?)
            })
            .await?;
        }
    }

    svc.notify_mail_write(args.account);
    if !affected.is_empty() {
        let ids: Vec<String> = affected.iter().map(|t| t.to_string()).collect();
        svc.events().changed(Change {
            kind: Kind::Thread,
            op: Op::Updated,
            id: None,
            ids,
            origin: None,
        });
    }
    Ok(())
}

/// The most addresses, and the most domains, one `block_senders` or
/// `unblock_senders` names.
const MAX_BLOCKED_AT_ONCE: usize = 1_000;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockSendersArgs {
    #[serde(default)]
    pub addresses: Vec<String>,
    /// Everybody at these registrable domains (`deals.top`).
    #[serde(default)]
    pub domains: Vec<String>,
    /// Mark them as spam: their mail goes to Spam rather than Trash.
    #[serde(default)]
    pub spam: Option<bool>,
    /// As `trash`'s: how long `undo_moves` can take back the held mail this
    /// moves.
    #[serde(default)]
    pub undo_seconds: Option<u32>,
}

/// What a call names, as the keys decisions are kept under. Refused whole
/// when any of it is not an address or a domain, so nothing is half done.
fn sender_keys(
    addresses: &[String],
    domains: &[String],
    screener: &Screener,
) -> CommandResult<Vec<SenderKey>> {
    if addresses.len() > MAX_BLOCKED_AT_ONCE || domains.len() > MAX_BLOCKED_AT_ONCE {
        return Err(CommandError::new(
            codes::INVALID,
            format!("name at most {MAX_BLOCKED_AT_ONCE} senders at once"),
        ));
    }
    let mut keys = Vec::with_capacity(addresses.len() + domains.len());
    for address in addresses {
        let key = mailbox_key(address);
        if !key.contains('@') {
            return Err(CommandError::new(codes::INVALID, "name a sender’s email address"));
        }
        keys.push(SenderKey::Address(key));
    }
    for domain in domains {
        let domain = domain.trim().trim_start_matches('@').to_lowercase();
        // Asked as an address is, so a subdomain is its organisation and a
        // public provider is nobody's.
        let Some(organisation) = organisation(&format!("anybody@{domain}"), screener) else {
            return Err(CommandError::new(
                codes::INVALID,
                format!("{domain} is a public mail domain: block one address there instead"),
            ));
        };
        keys.push(SenderKey::Organisation(organisation));
    }
    Ok(keys)
}

/// Block every sender named: their new mail goes to Trash as it arrives, or
/// to Spam when `spam`, with the Screener on or off, until
/// `unblock_senders`. Mail of theirs the Screener was holding goes there now,
/// and its ops are the answer, for `undo_moves`. What is already in the
/// person's folders is theirs to move.
async fn block_senders(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: BlockSendersArgs,
) -> CommandResult<Vec<jatayu_core::mail::Op>> {
    let vault = svc.require()?;
    let now = svc.now();
    let (spam, undo_seconds) = (args.spam == Some(true), args.undo_seconds);
    let again = vault.clone();
    let (keys, held) = blocking(move || {
        let keys = sender_keys(&args.addresses, &args.domains, &vault.screener()?)?;
        let accounts = vault.accounts()?;
        for key in &keys {
            for own in accounts.iter().flat_map(crate::mail::address::own_addresses) {
                let refused = match key {
                    SenderKey::Address(address) => {
                        (*address == mailbox_key(&own)).then_some("that is your own address")
                    }
                    SenderKey::Organisation(domain) => {
                        let mine = jatayu_core::vouch::sender_domain(&own);
                        (mine.as_ref() == Some(domain)).then_some("that is your own domain")
                    }
                };
                if let Some(why) = refused {
                    return Err(CommandError::new(codes::INVALID, why));
                }
            }
        }
        let screener = vault.update_screener(|screener| {
            screener.block(&keys, spam, now);
            screener.clone()
        })?;
        let owns: HashMap<AccountId, HashSet<String>> =
            accounts.iter().map(|a| (a.id, own_mailboxes(a))).collect();
        let mut held = Vec::new();
        for row in vault.screener_held(None)? {
            let Some(own) = owns.get(&row.account) else { continue };
            let Ok((_, messages)) = vault.thread(row.thread) else { continue };
            if newest_other_sender(&messages, own).is_some_and(|s| screener.blocks(&s, now)) {
                held.push(row.thread);
            }
        }
        Ok((keys, held))
    })
    .await?;
    if held.is_empty() {
        return Ok(Vec::new());
    }
    let moved = if spam {
        super::mail::spam_at(svc.clone(), held.clone(), undo_seconds).await
    } else {
        super::mail::batch_op_at(svc.clone(), held.clone(), OpKind::Trash, undo_seconds).await
    };
    let ops = match moved {
        Ok(ops) => ops,
        // All or nothing: whoever is told this failed is offered no Undo.
        Err(e) => {
            blocking(move || Ok(again.update_screener(|s| s.undo_block(&keys))?)).await?;
            return Err(e);
        }
    };
    svc.events().changed(Change {
        kind: Kind::Thread,
        op: Op::Updated,
        id: None,
        ids: held.iter().map(|t| t.to_string()).collect(),
        origin: None,
    });
    Ok(ops)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnblockSendersArgs {
    #[serde(default)]
    pub addresses: Vec<String>,
    #[serde(default)]
    pub domains: Vec<String>,
    /// Take back only the last block of each, just made: an earlier one
    /// stands again, and whoever was waiting in the Screener waits there
    /// again. What the Undo of a block asks for.
    #[serde(default)]
    pub undo: bool,
}

/// Stop blocking each: what was decided about them before, other than a
/// block, stands again. Mail already in Trash stays there.
async fn unblock_senders(
    svc: Arc<Service>,
    _ctx: Ctx,
    args: UnblockSendersArgs,
) -> CommandResult<()> {
    let vault = svc.require()?;
    let now = svc.now();
    blocking(move || {
        // Against the built-in list alone, with nothing the person added to
        // it: a domain blocked and later called public can still be let go.
        let keys = sender_keys(
            &args.addresses,
            &args.domains,
            &Screener { public_domains_removed: args.domains.clone(), ..Screener::default() },
        )?;
        vault.update_screener(|screener| match args.undo {
            true => screener.undo_block(&keys),
            false => screener.unblock(&keys, now),
        })?;
        Ok(())
    })
    .await
}

/// Put `threads` back where the Screener found them; the ones that were
/// held.
async fn release_held(
    vault: &Arc<jatayu_core::Vault>,
    threads: &[ThreadId],
) -> CommandResult<Vec<ThreadId>> {
    let (vault, threads) = (vault.clone(), threads.to_vec());
    blocking(move || {
        let mut released = Vec::new();
        for thread in threads {
            if vault.release_screener_thread(thread)? {
                released.push(thread);
            }
        }
        Ok(released)
    })
    .await
}

fn to_core_error(e: CommandError) -> jatayu_core::error::Error {
    jatayu_core::error::Error::Invalid(e.message)
}

/// The assistant's way to decide about a screened sender --
/// [`jatayu_assistant::tools::ScreenerHook`], over exactly the work the
/// command above does, so the tool and a person's own click run the same
/// code.
///
/// A tool body runs on the blocking pool (see `agent::run_tool` and
/// `meta::run_tool`), and the shared work is async, so each call blocks this
/// thread on the runtime that dispatched it, the way
/// `ToolCalendarWriter`'s does.
pub(crate) struct ToolMailScreener {
    svc: Arc<Service>,
    runtime: tokio::runtime::Handle,
}

impl ToolMailScreener {
    /// Built on the blocking thread a tool is about to run on, which has the
    /// runtime's context entered -- `Handle::current` finds it there.
    pub(crate) fn new(svc: Arc<Service>) -> Self {
        Self { svc, runtime: tokio::runtime::Handle::current() }
    }
}

impl jatayu_assistant::tools::ScreenerHook for ToolMailScreener {
    fn screen_sender(
        &self,
        request: &jatayu_assistant::tools::ScreenSenderRequest,
    ) -> jatayu_core::error::Result<()> {
        let verdict = match request.verdict {
            jatayu_assistant::tools::ScreenVerdict::Allow => ScreenVerdict::Allow,
            jatayu_assistant::tools::ScreenVerdict::AllowOrganisation => {
                ScreenVerdict::AllowOrganisation
            }
            jatayu_assistant::tools::ScreenVerdict::Block => ScreenVerdict::Block,
            jatayu_assistant::tools::ScreenVerdict::Keep => ScreenVerdict::Keep,
        };
        let args = ScreenSenderArgs {
            account: request.account,
            email: request.email.clone(),
            verdict,
            category: request.category.clone(),
            remove_all: Some(request.remove_all),
            unsubscribe: Some(request.unsubscribe),
        };
        self.runtime.block_on(apply_screen_sender(self.svc.clone(), args)).map_err(to_core_error)
    }
}

pub static COMMANDS: &[crate::command::Command] = &[
    command! {
        name: "screener", scope: Mail, effect: Read,
        args: Nothing, returns: "ScreenerView", signature: &[],
        run: screener,
    },
    command! {
        name: "screener_count", scope: Mail, effect: Read,
        args: Nothing, returns: "number", signature: &[],
        run: screener_count,
    },
    command! {
        name: "set_screener", scope: Mail, effect: Write,
        change: Settings/Updated,
        args: SetScreenerArgs, returns: "void",
        signature: &[
            ("on", "boolean | null", false),
            ("letUrgentThrough", "boolean | null", false),
            ("publicDomainsAdded", "string[] | null", false),
            ("publicDomainsRemoved", "string[] | null", false),
        ],
        run: set_screener,
    },
    command! {
        name: "screen_sender", scope: Mail, effect: Write,
        change: Settings/Updated,
        records: Says("Screened a sender"),
        args: ScreenSenderArgs, returns: "void",
        signature: &[
            ("account", "AccountId", true),
            ("email", "string", true),
            ("verdict", "string", true),
            ("category", "string | null", false),
            ("removeAll", "boolean | null", false),
            ("unsubscribe", "boolean | null", false),
        ],
        run: screen_sender,
    },
    command! {
        name: "block_senders", scope: Mail, effect: Write,
        change: Settings/Updated,
        records: Says("Blocked a sender"),
        args: BlockSendersArgs, returns: "Op[]",
        signature: &[
            ("addresses", "string[]", false),
            ("domains", "string[]", false),
            ("spam", "boolean | null", false),
            ("undoSeconds", "number | null", false),
        ],
        run: block_senders,
    },
    command! {
        name: "unblock_senders", scope: Mail, effect: Write,
        change: Settings/Updated,
        records: Says("Unblocked a sender"),
        args: UnblockSendersArgs, returns: "void",
        signature: &[
            ("addresses", "string[]", false),
            ("domains", "string[]", false),
            ("undo", "boolean", false),
        ],
        run: unblock_senders,
    },
];
