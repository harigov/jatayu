//! Which tools every kind of turn is offered, written down.
//!
//! `tests/offered_tools.txt` lists, for each kind of turn [`build`] tells
//! apart, the names of the tools it is handed in the order the model is given
//! them, and then a hash of each tool's description and schema. So a tool that
//! moves, appears, goes or is worded differently is a diff somebody reads,
//! rather than something a change to the tool tables does unnoticed.
//!
//! It is a unit test because [`build`] and [`TurnMeta`] are this crate's own.
//! To accept a change: `UPDATE_SURFACE=1 cargo test -p jatayu-service --lib
//! offered`, and read the diff.

use super::*;
use jatayu_assistant::tools::{Domain, Kit, KitSet};
use jatayu_core::account::{Account, AgentMailAccess, Provider};
use jatayu_core::agent::proactive::Pass;
use jatayu_core::connection::{
    AuthMethod, Connection, ConnectionState, RemoteTool, ServerInfo, Transport,
};
use jatayu_core::imagegen::{ImageConfig, ImageGeneratorConfig};
use jatayu_core::llm::{LLMConfig, ModelSettings, ModelSlot};
use rig_agent::core::completion::ToolDefinition;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The provider the mail account has been told its mail goes to.
const PROVIDER: &str = "a model";

/// Somebody to ask, a keyboard to type at and a tab to act in: only whether
/// each is there decides what is offered, so none of them does anything.
struct Present;

impl Asker for Present {
    fn confirm(
        &self,
        _kind: &str,
        _subject: &str,
        _can_park: bool,
        _site: Option<&str>,
    ) -> futures::future::BoxFuture<'static, ConfirmAnswer> {
        Box::pin(async { ConfirmAnswer::Decline })
    }
    fn ask(
        &self,
        _question: String,
        _choices: Vec<String>,
    ) -> futures::future::BoxFuture<'static, Option<String>> {
        Box::pin(async { None })
    }
}

impl Typist for Present {
    fn type_text(&self, _text: String) -> futures::future::BoxFuture<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl crate::tab::Tab for Present {
    fn run(
        &self,
        _call: crate::tab::TabCall,
    ) -> futures::future::BoxFuture<'static, Result<serde_json::Value, String>> {
        Box::pin(async { Err("not in a test".to_string()) })
    }
    fn gone(&self) -> futures::future::BoxFuture<'static, ()> {
        Box::pin(std::future::pending())
    }
}

/// A vault with everything a tool can be gated on: a mail account the
/// assistant may use in full, a connection, a picture model with its key and
/// the switch for looking through files. `unattended` is whether the
/// connection may be used with nobody watching.
fn equipped(unattended: bool) -> (Arc<Vault>, tempfile::TempDir) {
    let (vault, dir) = bare();
    let mut account = Account::new(Provider::Google, "me@example.com");
    account.services.mail = true;
    account.services.calendar = true;
    account.assistant_provider_acknowledged = Some(PROVIDER.into());
    account.assistant_access = AgentMailAccess { send: true, ..AgentMailAccess::default() };
    vault.save_account(&account).unwrap();
    vault
        .save_model_settings(&ModelSettings {
            image: Some(ImageConfig::new(ImageGeneratorConfig::OpenAi {
                model: "gpt-image-1".into(),
            })),
            ..ModelSettings::default()
        })
        .unwrap();
    vault.set_model_key(ModelSlot::Image, "key").unwrap();
    connect(&vault, unattended);
    let mut files = vault.files_settings().unwrap();
    files.assistant_access = true;
    vault.save_files_settings(&files).unwrap();
    (vault, dir)
}

fn bare() -> (Arc<Vault>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let vault = jatayu_vault::create(
        dir.path(),
        jatayu_core::VaultConfig { password: None, ..Default::default() },
    )
    .unwrap();
    (Arc::new(vault), dir)
}

fn connect(vault: &Vault, unattended: bool) {
    let mut connection = Connection::new(
        "Linear",
        Transport::Http { url: "https://mcp.linear.app/mcp".into(), headers: vec![] },
        AuthMethod::None,
    );
    connection.unattended = unattended;
    vault.save_connection(connection).unwrap();
}

/// Every switch on.
fn everything_on() -> AgentSettings {
    AgentSettings {
        enabled: true,
        web: true,
        browser: true,
        desktop: true,
        see_screen: true,
        use_computer: true,
        timezone: Some("UTC".into()),
        ..AgentSettings::default()
    }
}

/// A turn somebody typed in the window, not routed.
fn typed() -> TurnMeta {
    TurnMeta {
        service: Arc::new(Service::new()),
        conversation: ConversationId::new(),
        reply_only: false,
        unattended: false,
        job: false,
        withheld: Vec::new(),
        project: false,
        follow_up: false,
        max_steps: 8,
        turn_id: "turn".into(),
        drafting: None,
        asker: None,
        spoken: false,
        typist: None,
        desk: None,
        tab: None,
        typing: TypingRule::default(),
        read_only: false,
        effort: None,
        effort_refused: Arc::default(),
        kits: kits::Loads::everything(),
        counted: Arc::default(),
        kept: Arc::default(),
    }
}

/// The kinds of turn, each as `run` in `turn.rs` would describe it.
fn kinds() -> Vec<(String, TurnMeta)> {
    let desk: Arc<dyn crate::desk::Desk> = Arc::new(crate::desk::testing::FakeDesk::able());
    let chat = TurnMeta { desk: Some(desk.clone()), ..typed() };
    let talked = TurnMeta { spoken: true, typist: Some(Arc::new(Present)), ..chat.clone() };
    let call = TurnMeta { spoken: true, ..typed() };
    let routine = TurnMeta { unattended: true, ..typed() };
    let asking = TurnMeta { asker: Some(Arc::new(Present)), ..routine.clone() };
    let dream = |pass| TurnMeta {
        drafting: Some(Drafting { pass, ..Drafting::default() }),
        ..routine.clone()
    };
    let job = TurnMeta { job: true, withheld: withheld_for(true).to_vec(), ..routine.clone() };
    let lent = TurnMeta { tab: Some(Arc::new(Present)), read_only: true, ..typed() };
    let routed = |kits: KitSet, turn: &TurnMeta| TurnMeta {
        kits: kits::Loads::routed(kits),
        ..turn.clone()
    };

    let mut kinds: Vec<(String, TurnMeta)> = [
        ("chat from another device", typed()),
        ("chat at this computer", chat.clone()),
        ("voice at this computer, with the talk key", talked.clone()),
        ("voice on a call", call.clone()),
        (
            "a reply that is all the panel shows",
            TurnMeta { reply_only: true, unattended: true, ..chat.clone() },
        ),
        (
            "a reply on the panel, with somebody to ask",
            TurnMeta { reply_only: true, asker: Some(Arc::new(Present)), ..chat.clone() },
        ),
        ("the follow-up to a job", TurnMeta { follow_up: true, ..chat.clone() }),
        ("asked from a browser tab", lent),
        ("asked about a page, no tab", TurnMeta { read_only: true, ..typed() }),
        ("a routine", routine.clone()),
        ("a routine that can ask", asking.clone()),
        ("a brief", TurnMeta { read_only: true, ..routine.clone() }),
        ("a dream", dream(None)),
        ("the nightly dream that plans", dream(Some(Pass::Nightly))),
        ("a daytime run", dream(Some(Pass::Daytime))),
        ("a job", job.clone()),
        ("a watch's look", TurnMeta { read_only: true, ..job.clone() }),
        ("a project", TurnMeta { project: true, asker: Some(Arc::new(Present)), ..job.clone() }),
        (
            "a caller kept from the private domains",
            TurnMeta { withheld: tools::PRIVATE_DOMAINS.to_vec(), ..typed() },
        ),
        (
            "a caller that holds only the assistant",
            TurnMeta {
                withheld: Domain::ALL.iter().copied().filter(|d| *d != Domain::Agent).collect(),
                ..typed()
            },
        ),
        ("routed: chat, the core", routed(KitSet::core(), &chat)),
        ("routed: chat, every kit", routed(KitSet::all(), &chat)),
        ("routed: voice, the core", routed(KitSet::core(), &talked)),
        ("routed: routine, the core", routed(KitSet::core(), &routine)),
        ("routed: routine, every kit", routed(KitSet::all(), &routine)),
    ]
    .into_iter()
    .map(|(name, turn)| (name.to_string(), turn))
    .collect();
    for kit in Kit::ALL {
        kinds.push((
            format!("routed: chat, the core and {}", kit.name()),
            routed(KitSet::core().with(kit), &chat),
        ));
    }
    kinds
}

async fn offered(
    vault: &Arc<Vault>,
    settings: &AgentSettings,
    turn: &TurnMeta,
) -> Vec<ToolDefinition> {
    let access = ModelAccess {
        tier: ModelTier::Medium,
        config: LLMConfig::medium(),
        key: Some("key".into()),
        acknowledgement: PROVIDER.into(),
        meter: None,
    };
    // Its own counted tools and kept text: they are one turn's, and the same
    // bundle is built here against more than one vault.
    let turn = TurnMeta { counted: Arc::default(), kept: Arc::default(), ..turn.clone() };
    let agent = build(&turn, vault.clone(), settings, &access, None, false).unwrap();
    agent.tool_definitions(None).await.unwrap()
}

/// `value` with every object's keys in order, so that the hash does not
/// depend on which features `serde_json` was built with.
fn sorted(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Object(map) => {
            let by_key: BTreeMap<_, _> = map.iter().collect();
            let fields: Vec<String> =
                by_key.iter().map(|(k, v)| format!("{k:?}:{}", sorted(v))).collect();
            format!("{{{}}}", fields.join(","))
        }
        serde_json::Value::Array(items) => {
            format!("[{}]", items.iter().map(sorted).collect::<Vec<_>>().join(","))
        }
        other => other.to_string(),
    }
}

fn hash(tool: &ToolDefinition) -> String {
    let said = format!("{:?}{}", tool.description, sorted(&tool.parameters));
    Sha256::digest(said.as_bytes()).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// The snapshot: the kinds of turn and their tools, then every definition.
///
/// A tool whose definition is not the first one seen under its name -- a
/// dream's writes, which also ask why -- is listed with its hash beside it.
struct Written {
    said: String,
    first: BTreeMap<String, String>,
    others: BTreeMap<String, Vec<String>>,
}

impl Written {
    fn kind(&mut self, name: &str, tools: &[ToolDefinition]) {
        writeln!(self.said, "== {name} ==").unwrap();
        for tool in tools {
            let hash = hash(tool);
            let first = self.first.entry(tool.name.clone()).or_insert_with(|| hash.clone());
            if *first == hash {
                writeln!(self.said, "{}", tool.name).unwrap();
                continue;
            }
            writeln!(self.said, "{} {hash}", tool.name).unwrap();
            let others = self.others.entry(tool.name.clone()).or_default();
            if !others.contains(&hash) {
                others.push(hash);
            }
        }
        self.said.push('\n');
    }

    fn finish(mut self) -> String {
        self.said.push_str("== definitions ==\n");
        for (name, first) in &self.first {
            let others = self.others.get(name).map(|o| format!(" {}", o.join(" ")));
            writeln!(self.said, "{name} {first}{}", others.unwrap_or_default()).unwrap();
        }
        self.said
    }
}

/// A connection whose server has helpers, which is what offers the three
/// helper tools.
fn connect_helpers(vault: &Vault) {
    let connection = vault
        .save_connection(Connection::new(
            "Paseo",
            Transport::Http { url: "http://127.0.0.1:1/mcp".into(), headers: vec![] },
            AuthMethod::None,
        ))
        .unwrap();
    let tool = |name: &str| RemoteTool {
        name: name.into(),
        title: None,
        description: String::new(),
        input_schema: serde_json::json!({ "type": "object" }),
        hints: Default::default(),
    };
    let state = ConnectionState {
        server: Some(ServerInfo {
            name: "agent-mcp".into(),
            version: "1".into(),
            protocol_version: String::new(),
            instructions: None,
        }),
        tools: vec![tool("list_agents"), tool("send_agent_prompt")],
        ..Default::default()
    };
    vault.save_connection_state(connection.id, state).unwrap();
}

/// Every tool a turn is handed that is not the catalogue's has a spec, and
/// every spec is handed to some turn. A tool the core files in a kit reaches
/// a routed chat with that kit and not one with the core alone; one it does
/// not file is offered to the core.
#[tokio::test]
async fn every_tool_the_service_builds_has_a_spec() {
    crate::browser::PRETENDED.set(Some(true));
    let (vault, _dir) = equipped(false);
    connect_helpers(&vault);
    let settings = everything_on();
    let mut built = std::collections::BTreeSet::new();
    let mut with_core = std::collections::BTreeSet::new();
    let mut with_kit = std::collections::BTreeSet::new();
    for (name, turn) in kinds() {
        for tool in offered(&vault, &settings, &turn).await {
            if tools::find(&tool.name).is_some() {
                continue;
            }
            if name.starts_with("routed: ") && name.ends_with(", the core") {
                with_core.insert(tool.name.clone());
            }
            if let Some(kit) = tools::kit_of(&tool.name)
                && name == format!("routed: chat, the core and {}", kit.name())
            {
                with_kit.insert(tool.name.clone());
            }
            built.insert(tool.name);
        }
    }
    let declared: std::collections::BTreeSet<String> =
        service_tools::all().map(|t| t.name.to_string()).collect();
    assert_eq!(built, declared, "built (left) and declared (right) differ");
    for name in &built {
        // One the core does not file is offered only where there is
        // somebody to ask, somebody talking or a tab, which no routed turn
        // with the core alone is here: nothing more to check of it.
        if let Some(kit) = tools::kit_of(name) {
            assert!(!with_core.contains(name), "{name} is in {} and core too", kit.name());
            assert!(with_kit.contains(name), "{name} is not offered with {}", kit.name());
        }
    }
}

/// Undoing by asking, saving a line of theirs and looking back over what
/// happened are for a chat somebody is having: never a run nobody watches.
#[tokio::test]
async fn an_unwatched_run_cannot_undo_or_save_a_line() {
    let (vault, _dir) = equipped(true);
    let settings = everything_on();
    let ours = [LIST_CHANGES, LIST_ACTIVITY, UNDO_CHANGE, SAVE_MY_LINE];
    for (name, turn) in kinds() {
        let tools = offered(&vault, &settings, &turn).await;
        let has = tools.iter().any(|t| ours.contains(&t.name.as_str()));
        if turn.unattended || turn.job || turn.drafting.is_some() || turn.read_only {
            assert!(!has, "{name}");
        }
    }
    let chat = offered(&vault, &settings, &typed()).await;
    for wanted in ours {
        assert!(chat.iter().any(|t| t.name == wanted), "{wanted}");
    }
}

#[tokio::test]
async fn every_kind_of_turn_is_offered_what_was_written_down() {
    // A machine with a browser, whatever this one has.
    crate::browser::PRETENDED.set(Some(true));
    let mut written =
        Written { said: String::new(), first: BTreeMap::new(), others: BTreeMap::new() };

    let (vault, _dir) = equipped(false);
    let settings = everything_on();
    for (name, turn) in kinds() {
        written.kind(&name, &offered(&vault, &settings, &turn).await);
    }

    // What the switches and the vault take away, from a turn that would
    // otherwise have it.
    let desk: Arc<dyn crate::desk::Desk> = Arc::new(crate::desk::testing::FakeDesk::able());
    let chat = TurnMeta { desk: Some(desk), ..typed() };
    let routine = TurnMeta { unattended: true, ..typed() };
    for (name, settings) in [
        ("chat, the web off", AgentSettings { web: false, ..everything_on() }),
        ("chat, the browser off", AgentSettings { browser: false, ..everything_on() }),
        ("chat, the desktop off", AgentSettings { desktop: false, ..everything_on() }),
        ("chat, the screen not seen", AgentSettings { see_screen: false, ..everything_on() }),
        ("chat, the computer not used", AgentSettings { use_computer: false, ..everything_on() }),
    ] {
        written.kind(name, &offered(&vault, &settings, &chat).await);
    }
    crate::browser::PRETENDED.set(Some(false));
    written.kind("chat, no browser on this machine", &offered(&vault, &settings, &chat).await);
    crate::browser::PRETENDED.set(Some(true));

    let (unattended, _dir) = equipped(true);
    written.kind(
        "a routine, a connection allowed unattended",
        &offered(&unattended, &settings, &routine).await,
    );
    let (plain, _dir) = bare();
    written.kind(
        "chat, a new vault and nothing switched on",
        &offered(&plain, &AgentSettings::default(), &typed()).await,
    );
    written.kind("chat, a new vault and the web on", &offered(&plain, &settings, &typed()).await);

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/offered_tools.txt");
    let current = written.finish();
    if std::env::var("UPDATE_SURFACE").is_ok() {
        std::fs::write(&path, current).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        recorded == current,
        "what a turn is offered has changed: the tools, their order or their wording.\n\n\
         Then: UPDATE_SURFACE=1 cargo test -p jatayu-service --lib offered\n"
    );
}
