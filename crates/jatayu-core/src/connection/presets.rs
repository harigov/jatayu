//! The services Settings → Connections offers to add, as data.
//!
//! A preset only fills in a form: an address or a command, how it signs in,
//! and the few things that have to come from the person. Everything in it
//! stays editable, and a connection keeps working when its preset changes or
//! goes, because nothing but the panel reads [`Preset::key`].
//!
//! # Adding one
//!
//! A row in its category's file, near the top if many people use it and in
//! alphabetical order if not. Use the service's own server, at the address
//! its own documentation gives, and try it before adding it: ask the address
//! without signing in, and read what it says about how to
//! (`docs/plans/connections.md`, "Adding a service"). Then
//! `UPDATE_PRESETS=1 cargo test --profile checked -p jatayu-core presets`
//! writes the copy the interface's mock reads.
//!
//! A key is never renamed: connections people have made name it.

mod automation;
mod code;
mod customers;
mod data;
mod life;
mod money;
mod other;
mod talk;
mod watch;
mod work;

use serde::Serialize;

use super::{AuthMethod, SIGN_IN_PORT, Transport};

/// A filled-in form for a service people commonly connect. Everything in it
/// stays editable.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub key: String,
    pub name: String,
    pub description: String,
    /// Which heading the picker draws it under.
    pub category: Category,
    /// Other words somebody may look for it by: an older name, what it is
    /// part of, what it is for.
    pub also: Vec<String>,
    /// The address, or a program's arguments, may have gaps, `{account}`,
    /// each filled by a [`NeedKind::Address`] need of that name.
    pub transport: Transport,
    pub auth: AuthMethod,
    /// What the person has to supply before it works.
    pub needs: Vec<PresetNeed>,
    /// The same service at other addresses, one to choose: a region, or a
    /// trial copy. The first is the address in `transport`. Empty for one
    /// address.
    pub places: Vec<Place>,
    /// A sentence or two on setting it up, shown above the form.
    pub help: String,
    pub help_url: Option<String>,
}

/// What a service is for, in the order the picker draws them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Category {
    /// Projects, documents, files.
    Work,
    /// Messages and meetings.
    Talk,
    /// Code and what runs it.
    Code,
    /// Whether what runs is well.
    Watch,
    /// Customers: sales, support, marketing.
    Customers,
    Money,
    /// Databases and numbers.
    Data,
    /// Outside work.
    Life,
    /// Services that reach many others.
    Automation,
    /// This computer, and whatever is not listed.
    Other,
}

/// One address of a service that has several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub label: String,
    pub url: String,
}

/// One thing a preset needs from the person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PresetNeed {
    pub kind: NeedKind,
    /// The header or variable name, for `Header` and `Env`; the gap it fills,
    /// for `Address`.
    pub name: Option<String>,
    pub label: String,
    pub help: String,
    pub optional: bool,
    /// Nothing to hide, a region or a host name: typed in the open. It is
    /// kept with the secrets all the same.
    pub plain: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NeedKind {
    /// Part of the address, or of a program's arguments: the person's own
    /// account, site or project.
    Address,
    /// [`AuthMethod::OAuth::client_id`].
    ClientId,
    /// [`super::ConnectionSecret::client_secret`].
    ClientSecret,
    /// [`super::ConnectionSecret::bearer`].
    Token,
    /// A value in [`super::ConnectionSecret::headers`].
    Header,
    /// A value in [`super::ConnectionSecret::env`].
    Env,
}

impl Preset {
    fn new(
        category: Category,
        key: &str,
        name: &str,
        description: &str,
        transport: Transport,
        auth: AuthMethod,
    ) -> Self {
        Self {
            key: key.into(),
            name: name.into(),
            description: description.into(),
            category,
            also: Vec::new(),
            transport,
            auth,
            needs: Vec::new(),
            places: Vec::new(),
            help: String::new(),
            help_url: None,
        }
    }

    /// A server on the web that signs in with the person's own account there,
    /// and asks for nothing first.
    fn sign_in(category: Category, key: &str, name: &str, url: &str, description: &str) -> Self {
        let auth = AuthMethod::OAuth { client_id: None, scopes: Vec::new(), redirect_port: None };
        Self::new(category, key, name, description, http(url), auth)
    }

    /// A server on the web that takes a key from the person's account there.
    fn key(category: Category, key: &str, name: &str, url: &str, description: &str) -> Self {
        Self::new(category, key, name, description, http(url), AuthMethod::Bearer)
    }

    /// A server that asks for nothing at all.
    fn open(category: Category, key: &str, name: &str, url: &str, description: &str) -> Self {
        Self::new(category, key, name, description, http(url), AuthMethod::None)
    }

    /// A program run where the vault is.
    fn program(
        category: Category,
        key: &str,
        name: &str,
        command: &str,
        args: &[&str],
        description: &str,
    ) -> Self {
        let transport = Transport::Stdio {
            command: command.into(),
            args: strings(args),
            env: Vec::new(),
            cwd: None,
        };
        Self::new(category, key, name, description, transport, AuthMethod::None)
    }

    fn need(mut self, kind: NeedKind, name: Option<&str>, label: &str, help: &str) -> Self {
        let (name, label, help) = (name.map(Into::into), label.into(), help.into());
        self.needs.push(PresetNeed { kind, name, label, help, optional: false, plain: false });
        self
    }

    /// It signs in only through an app the person makes there, which is told
    /// the one address to come back to.
    fn own_app(self, id_help: &str, secret_help: Option<&str>) -> Self {
        let with_id = self.told_beforehand().need(NeedKind::ClientId, None, "Client ID", id_help);
        match secret_help {
            Some(help) => with_id.need(NeedKind::ClientSecret, None, "Client secret", help),
            None => with_id,
        }
    }

    /// It signs in like any other, once somebody there has allowed the one
    /// address to come back to.
    fn told_beforehand(mut self) -> Self {
        if let AuthMethod::OAuth { redirect_port, .. } = &mut self.auth {
            *redirect_port = Some(SIGN_IN_PORT);
        }
        self
    }

    /// What the service calls a client ID, where it has a word of its own.
    fn id_called(mut self, label: &str) -> Self {
        for need in self.needs.iter_mut().filter(|n| n.kind == NeedKind::ClientId) {
            need.label = label.into();
        }
        self
    }

    /// One of Google's for a Workspace account or a personal one. Google
    /// takes only a client the person makes, of the type for desktop apps,
    /// which may come back to any port on this computer. `more` is anything
    /// else to say.
    ///
    /// At `/mcp/v1self` where there is one: the tools at `/mcp/v1` may stop
    /// to ask through a form of their own, which this client does not draw.
    fn google(self, turn_on: &str, more: &str) -> Self {
        let help = format!(
            "Google signs in only through a client of your own. In a Google Cloud project, turn \
             on {turn_on}, then make an OAuth client of type Desktop app, with \u{201c}Use this \
             client for an AI-powered agent\u{201d} selected. {more}"
        );
        self.google_client(&help)
            .docs("https://developers.google.com/workspace/guides/configure-mcp-servers")
    }

    /// One of Google Cloud's.
    fn google_cloud(self, turn_on: &str, more: &str) -> Self {
        let help = format!(
            "Google signs in only through a client of your own. In your Google Cloud project, \
             turn on {turn_on}, then make an OAuth client of type Desktop app. Your account needs \
             the MCP Tool User role. {more}"
        );
        self.google_client(&help).docs("https://docs.cloud.google.com/mcp/authenticate-mcp")
    }

    fn google_client(self, help: &str) -> Self {
        let ours = "From the client you made in Google Cloud.";
        self.need(NeedKind::ClientId, None, "Client ID", ours)
            .need(NeedKind::ClientSecret, None, "Client secret", "From the same client.")
            .help(help.trim_end())
    }

    /// The key it takes: what the service calls it, and where it is.
    fn token(self, label: &str, help: &str) -> Self {
        self.need(NeedKind::Token, None, label, help)
    }

    /// A key sent in a header of the service's own.
    fn header(self, name: &str, label: &str, help: &str) -> Self {
        self.need(NeedKind::Header, Some(name), label, help)
    }

    /// A variable the program reads.
    fn env(self, name: &str, label: &str, help: &str) -> Self {
        self.need(NeedKind::Env, Some(name), label, help)
    }

    /// It can do without the last thing asked for.
    fn optional(mut self) -> Self {
        if let Some(need) = self.needs.last_mut() {
            need.optional = true;
        }
        self
    }

    /// The last thing asked for is no secret.
    fn plain(mut self) -> Self {
        if let Some(need) = self.needs.last_mut() {
            need.plain = true;
        }
        self
    }

    /// Part of the address, or of the arguments.
    ///
    /// Sent as optional, though nothing works without it: an app from before
    /// there were gaps draws no field for one, and would wait for it for
    /// ever. One that knows them asks by the gap still being there.
    fn gap(self, name: &str, label: &str, help: &str) -> Self {
        self.need(NeedKind::Address, Some(name), label, help).optional()
    }

    fn scopes(mut self, wanted: &[&str]) -> Self {
        if let AuthMethod::OAuth { scopes, .. } = &mut self.auth {
            *scopes = strings(wanted);
        }
        self
    }

    fn also(mut self, words: &[&str]) -> Self {
        self.also = strings(words);
        self
    }

    /// The same service elsewhere. The first has to be the address it was
    /// made with.
    fn places(mut self, places: &[(&str, &str)]) -> Self {
        self.places = places
            .iter()
            .map(|(label, url)| Place { label: (*label).into(), url: (*url).into() })
            .collect();
        self
    }

    /// What there is to know before adding it. That one signs in in the
    /// browser is said by the form.
    fn help(mut self, help: &str) -> Self {
        self.help = help.into();
        self
    }

    /// The page that says how to set it up.
    fn docs(mut self, url: &str) -> Self {
        self.help_url = Some(url.into());
        self
    }
}

/// Services that take `http://localhost` as a return address and say nothing
/// of `127.0.0.1`. By their address, as `env_for_args` goes by a command's
/// arguments, so that a connection made by hand is treated the same. One that
/// starts with a dot is every host that ends with it. The interface is given
/// the list, since it may be the one listening (`oauth-catch.ts`).
pub const LOCALHOST_BY_NAME: &[&str] =
    &["mcp.slack.com", "mcp.webexapis.com", "mcp.frontapp.com", "mcp.hubspot.com", ".dynamics.com"];

/// Whether a sign-in at `url` has to come back to `localhost` by name.
pub fn comes_back_to_localhost(url: &str) -> bool {
    let Ok(url) = url::Url::parse(url.trim()) else { return false };
    url.host_str().is_some_and(|host| {
        LOCALHOST_BY_NAME
            .iter()
            .any(|by| host == *by || (by.starts_with('.') && host.ends_with(by)))
    })
}

/// The names in braces in an address, or in a program's arguments: what has to
/// come from the person. Lower-case letters and dashes and nothing else, so
/// that braces which mean something to a service are not taken for one.
pub(super) fn gaps(text: &str) -> impl Iterator<Item = &str> {
    text.split('{').skip(1).filter_map(|rest| rest.split_once('}')).map(|(name, _)| name).filter(
        |name| !name.is_empty() && name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
    )
}

fn http(url: &str) -> Transport {
    Transport::Http { url: url.into(), headers: Vec::new() }
}

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_string()).collect()
}

/// Every preset, in the order the panel offers them.
pub fn presets() -> Vec<Preset> {
    [
        work::all(),
        talk::all(),
        code::all(),
        watch::all(),
        customers::all(),
        money::all(),
        data::all(),
        life::all(),
        automation::all(),
        other::all(),
    ]
    .concat()
}

/// The preset called `key`.
pub fn preset(key: &str) -> Option<Preset> {
    presets().into_iter().find(|p| p.key == key)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;
    use crate::connection::Connection;

    /// Everything of a preset's that may have gaps: its address, every other
    /// place it is at, and its arguments.
    fn templates(p: &Preset) -> Vec<String> {
        match &p.transport {
            Transport::Http { url, .. } => {
                std::iter::once(url).chain(p.places.iter().map(|at| &at.url)).cloned().collect()
            }
            Transport::Stdio { args, .. } => vec![args.join(" ")],
        }
    }

    fn template_braces(p: &Preset) -> bool {
        templates(p).iter().any(|t| t.matches(['{', '}']).count() != 2 * gaps(t).count())
    }

    /// Every rule at once, so that a new row hears of all it breaks.
    #[test]
    fn every_row_can_be_added_as_it_stands() {
        let mut wrong = Vec::new();
        let mut keys = BTreeSet::new();
        let mut names = BTreeMap::new();
        for p in presets() {
            let mut say = |what: &str| wrong.push(format!("{}: {what}", p.key));
            if !keys.insert(p.key.clone()) {
                say("the key is taken");
            }
            if let Some(other) = names.insert(p.name.to_lowercase(), p.key.clone()) {
                say(&format!("{other} has the same name"));
            }
            if p.description.chars().count() > 90 || !p.description.ends_with('.') {
                say("the description is one sentence of at most 90 characters");
            }
            if p.help.chars().count() > 360 {
                say("the help is too long to be read");
            }
            for text in [&p.description, &p.help].into_iter().chain(p.needs.iter().map(|n| &n.help))
            {
                if text.contains(['\'', '"', '\u{2014}'])
                    || text.contains("  ")
                    || text.trim() != *text
                {
                    say(&format!("how it is written: {text}"));
                }
            }
            for need in &p.needs {
                if need.help.chars().count() > 90 {
                    say(&format!("the hint for {} is over one line", need.label));
                }
                let named =
                    matches!(need.kind, NeedKind::Address | NeedKind::Header | NeedKind::Env);
                if named != need.name.is_some() {
                    say(&format!("{} has a name where it shouldn't, or none", need.label));
                }
            }
            // The gaps and what fills them are the same list.
            let asked: BTreeSet<_> = p
                .needs
                .iter()
                .filter(|n| n.kind == NeedKind::Address)
                .filter_map(|n| n.name.as_deref())
                .collect();
            for template in templates(&p) {
                if gaps(&template).collect::<BTreeSet<_>>() != asked {
                    say(&format!("the gaps in {template} are not the ones asked for"));
                }
            }
            if template_braces(&p) {
                say("something in braces is no gap");
            }
            if let (Some(first), Transport::Http { url, .. }) = (p.places.first(), &p.transport)
                && first.url != *url
            {
                say("its first place is not its address");
            }
            // What is to be written down there is on the form.
            let port = match &p.auth {
                AuthMethod::OAuth { redirect_port, .. } => redirect_port.is_some(),
                _ => false,
            };
            if p.help.contains("return address") != port {
                say("the return address is spoken of and not shown, or the other way about");
            }
            // A client ID is asked for where there is a sign-in to use it.
            let asks = |kind| p.needs.iter().any(|n| n.kind == kind);
            if asks(NeedKind::ClientId) && !matches!(p.auth, AuthMethod::OAuth { .. }) {
                say("a client ID without a sign-in");
            }
            if asks(NeedKind::Token) != matches!(p.auth, AuthMethod::Bearer) {
                say("a key is asked for, or sent, but not both");
            }
            if p.key.starts_with("custom-") {
                continue;
            }
            for template in templates(&p) {
                let filled = asked
                    .iter()
                    .fold(template, |t, name| t.replace(&format!("{{{name}}}"), "acme"));
                let (mut headers, mut env) = (Vec::new(), Vec::new());
                for need in &p.needs {
                    match need.kind {
                        NeedKind::Header => headers.extend(need.name.clone()),
                        NeedKind::Env => env.extend(need.name.clone()),
                        _ => {}
                    }
                }
                let transport = match &p.transport {
                    Transport::Http { .. } => Transport::Http { url: filled, headers },
                    Transport::Stdio { command, args, .. } => Transport::Stdio {
                        command: command.clone(),
                        args: args.clone(),
                        env,
                        cwd: None,
                    },
                };
                if let Err(e) = Connection::new(&*p.name, transport, p.auth.clone()).validate() {
                    say(&format!("can't be saved: {e}"));
                }
            }
        }
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    /// Connections people have made name these.
    #[test]
    fn no_key_is_ever_dropped() {
        for key in [
            "slack",
            "google-drive",
            "linear",
            "github",
            "paseo",
            "chrome",
            "datadog",
            "custom-http",
            "custom-stdio",
        ] {
            assert!(preset(key).is_some(), "{key} is gone");
        }
    }

    /// The blank forms are at the very end, where the panel looks for them.
    #[test]
    fn categories_are_together_and_the_blank_forms_last() {
        let all = presets();
        assert!(all.is_sorted_by_key(|p| p.category));
        let last: Vec<_> = all.iter().rev().take(2).map(|p| p.key.as_str()).collect();
        assert_eq!(last, ["custom-stdio", "custom-http"]);
    }

    #[test]
    fn a_service_that_goes_by_the_letter_comes_back_to_localhost() {
        assert!(comes_back_to_localhost("https://mcp.slack.com/mcp"));
        assert!(comes_back_to_localhost(" https://contoso.crm.dynamics.com/api/mcp"));
        assert!(!comes_back_to_localhost("https://mcp.slack.com.example.com/mcp"));
        assert!(!comes_back_to_localhost("https://notdynamics.com/api/mcp"));
        assert!(!comes_back_to_localhost("https://mcp.linear.app/mcp"));
        assert!(!comes_back_to_localhost("mcp.slack.com"));
        // Before its gap is filled, too: the form shows the address by then.
        let Some(Transport::Http { url, .. }) =
            preset("microsoft-dynamics-365").map(|p| p.transport)
        else {
            panic!("no Dynamics")
        };
        assert!(url.contains('{') && comes_back_to_localhost(&url), "{url}");
    }

    /// What the interface's stand-in for the server offers, so that the panel
    /// can be looked at with the real list: one to a line, so that a change
    /// reads as what it is. Written with `UPDATE_PRESETS=1`.
    #[test]
    fn the_interface_has_the_same_list() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ui/src/lib/generated/presets.json");
        let rows: Vec<_> = presets().iter().map(|p| serde_json::to_string(p).unwrap()).collect();
        let now = format!(
            "{{\n\"localhostOnly\": {},\n\"presets\": [\n{}\n]\n}}\n",
            serde_json::to_string(LOCALHOST_BY_NAME).unwrap(),
            rows.join(",\n")
        );
        if std::env::var_os("UPDATE_PRESETS").is_some() {
            std::fs::write(path, &now).unwrap();
            return;
        }
        let kept = std::fs::read_to_string(path).unwrap_or_default().replace("\r\n", "\n");
        assert!(
            kept == now,
            "ui/src/lib/generated/presets.json is out of date. Run \
             UPDATE_PRESETS=1 cargo test --profile checked -p jatayu-core presets"
        );
    }
}
