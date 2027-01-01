use super::*;

impl AgentHook for ConfirmGate {
    /// A call to a tool this turn was not offered. Rig ends the run on one by
    /// default, which loses a whole turn to what is usually a tool in a kit
    /// not loaded yet -- "send it" names no mail, and the model reaches for
    /// `send_draft` anyway. So the model is asked again, told what to do
    /// instead: load the kit the tool is in (`load_tools`, which every routed
    /// turn has, and whose call rebuilds the agent with the kit's tools); or,
    /// for a tool whose kit is loaded but which this turn still may not use,
    /// and for a name nobody knows, to carry on without it.
    ///
    /// Asked again rather than skipped: a skipped call to an unknown tool
    /// leaves the model's step as an assistant message with nothing in it,
    /// which providers refuse when the run carries on.
    async fn on_invalid_tool_call(
        &self,
        _ctx: &HookContext,
        event: &InvalidToolCallContext,
    ) -> Option<InvalidToolCallAction> {
        Some(InvalidToolCallAction::Retry {
            feedback: invalid_call_feedback(event.tool_name.trim(), &self.kits),
        })
    }

    async fn on_tool_call(&self, _ctx: &HookContext, event: HookToolCall<'_>) -> ToolCallAction {
        let name = event.tool_name.to_string();
        // Rig's own correlator rather than the provider's id: it is always
        // present, and it is what the result event carries -- so a card
        // raised here is closed by the right result.
        let call_id = event.internal_call_id.to_string();
        // Arguments arrive as the JSON text the model produced. Parsed for
        // the panel's sake; a model that emitted something unparseable is
        // rig's to reject, not this hook's.
        let arguments: serde_json::Value =
            serde_json::from_str(event.args).unwrap_or(serde_json::Value::Null);

        self.ledger.lock().unwrap().push(Ran {
            call: ToolCall {
                id: call_id.clone(),
                name: name.clone(),
                arguments: arguments.clone(),
            },
            outcome: None,
            ids: Vec::new(),
            saved_kind: None,
            mail_link: None,
            files: Vec::new(),
            links: Vec::new(),
            did: None,
        });

        // In line with the rest of the step, in the order they were written:
        // nothing is waited for before this. See `lanes`.
        self.lanes.enter(&call_id, self.shares_a_lane(&name, &arguments)).await;

        // The dream's one note. Checked before anything else -- a call over
        // budget is refused whatever `must_confirm` would otherwise say,
        // because there is no "ask first" for a dream: nobody is watching.
        if name == "create_note"
            && let Some(budget) = &self.note_budget
            && !take_one(budget)
        {
            (self.channel)(AgentEvent::ToolFinished {
                call_id: call_id.clone(),
                name: name.clone(),
                ok: false,
                summary: "declined: a dream may write one note per run".into(),
                mail_link: None,
                files: Vec::new(),
                links: Vec::new(),
            });
            return ToolCallAction::Skip(
                "You have already written this run's one note. Do not write another -- say \
                 whatever else is left in your final reply instead."
                    .into(),
            );
        }

        // The browser's tools are judged on the page as the browser has it,
        // which takes asking the browser -- see `browser_call`.
        if crate::browser::is_tool(&name) {
            return self.browser_call(call_id, name, arguments).await;
        }

        // The browser tab a question was asked from: judged, and asked about,
        // in the extension that acts in it, which can see the page at the
        // moment of acting and is where the person is looking -- see
        // `crate::tab`. Nothing else is asked here.
        if crate::tab::is_tool(&name) {
            (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
            return ToolCallAction::Run;
        }

        // The mouse and keyboard are judged on what the steps would do, and
        // where -- see `control_call`.
        if name == crate::desk::screen_tools::USE {
            return self.control_call(call_id, name, arguments).await;
        }

        // Going to a place by name is judged on where, and on what is in front
        // now -- see `place_call`.
        if crate::desk::places::tools::is_tool(&name) {
            return self.place_call(call_id, name, arguments).await;
        }

        // A connected service's tool is judged on that tool's own policy,
        // which the person set per tool -- see `connection_call`. Searching
        // for one never asks: it only reads what was already listed.
        if name == crate::connections::tools::USE {
            return self.connection_call(call_id, name, arguments).await;
        }

        // Passing words or an answer on to a helper is judged by the
        // heard-right rule -- see `relay_call` -- and asked alone, never
        // together with other calls: what is agreed to is these words, to
        // this helper.
        if crate::notices::tools::relays(&name) {
            return self.relay_call(call_id, name, arguments).await;
        }

        // Cards of a page's own links open them as reading would, and are
        // held to the same count -- see `one_link_too_many`.
        if name == SHOW_LINKS
            && let Some(address) = self.one_link_too_many(&arguments)
        {
            (self.channel)(AgentEvent::ToolFinished {
                call_id,
                name,
                ok: false,
                summary: "too many of a page\u{2019}s links".into(),
                mail_link: None,
                files: Vec::new(),
                links: Vec::new(),
            });
            return ToolCallAction::Skip(format!(
                "Nothing was shown: {address} is one more of a page's own links than can be \
                 opened without asking them. Show fewer from that site."
            ));
        }

        // A card fetches its page, so an address the model put together is
        // refused where reading one would stop to ask -- see `made_up_link`.
        if name == SHOW_LINKS
            && let Some(address) = self.made_up_link(&arguments)
        {
            (self.channel)(AgentEvent::ToolFinished {
                call_id,
                name,
                ok: false,
                summary: "an address no search had found".into(),
                mail_link: None,
                files: Vec::new(),
                links: Vec::new(),
            });
            return ToolCallAction::Skip(format!(
                "Nothing was shown: {address} did not come from a search, a page you read or \
                 the person, so it may not be there. Find it with web_search and use the \
                 address exactly as it comes back. If you are sure of it, write it in your \
                 reply as an ordinary link instead."
            ));
        }

        // Their own browser has to be there before they are asked to let it be
        // used -- and is not used unasked because it came back in between.
        if in_their_browser(&name, &arguments) && !self.service.state.own_browser.connected() {
            (self.channel)(AgentEvent::ToolFinished {
                call_id,
                name,
                ok: false,
                summary: "their browser is not connected".into(),
                mail_link: None,
                files: Vec::new(),
                links: Vec::new(),
            });
            return ToolCallAction::Skip(format!(
                "{} Do not try it again; look for another page that says the same, or say \
                 plainly that you could not read this one.",
                crate::browser::own::NOT_CONNECTED
            ));
        }

        // Already answered, as one of several asked about together.
        if let Some(together) = self.answered_together(&name, &arguments) {
            return self.as_answered(together, call_id, name, arguments);
        }

        // A page the page rule would ask about, on a website a model vouches
        // for, is opened if its address only names it -- see `vet`.
        if let Some(address) = self.address_to_vet(&name, &arguments) {
            self.vet(&name, address).await;
        }
        let mut kind = self.confirmation(&name, &arguments);
        // What finished while this one waited gave it something to ask. One
        // question at a time, and nothing else running while it is put.
        if kind.is_some() && self.lanes.is_sharing(&call_id) {
            self.lanes.have_alone(&call_id).await;
            kind = self.confirmation(&name, &arguments);
        }
        let Some(kind) = kind else {
            self.count_page_links(&name, &arguments);
            (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
            return ToolCallAction::Run;
        };

        let subject = match kind {
            "fetch" if name == crate::desk::tools::SEARCH_SITE => {
                self.search_address(&arguments).unwrap_or_default()
            }
            // What would go on the clipboard, all of it, as for typing.
            "copy" => arguments.get("text").and_then(Value::as_str).unwrap_or_default().to_string(),
            // An application or a file opened on their computer: named, as
            // an address would be.
            "fetch"
                if name == crate::desk::tools::OPEN
                    && fetched_address(&name, &arguments).is_none() =>
            {
                self.open_subject(&arguments)
            }
            "fetch" | "own_browser" => fetch_subject(&name, &arguments),
            // The addresses themselves, whole, for the same reason.
            "routine" => {
                self.unvouched_routine_addresses(&name, &arguments).unwrap_or_default().join(" ")
            }
            "rewrite" => self.rewrite_subject(&name, &arguments),
            "keep" => self.keep_subject(&name, &arguments),
            // What would be typed, all of it: the card is where it is read.
            "desktop" => typed_text(&arguments).unwrap_or_default().to_string(),
            _ => self.describe(&name, &arguments),
        };
        self.put_to_person(kind, subject, call_id, name, arguments).await
    }

    /// Ask once about every call in this step that would otherwise stop to
    /// ask on its own -- see [`ConfirmGate::ask_together`].
    async fn on_model_turn_finished(
        &self,
        _ctx: &HookContext,
        event: ModelTurnFinished<'_>,
    ) -> ModelTurnAction {
        self.lanes.clear();
        self.ask_together(event.content).await;
        ModelTurnAction::continue_run()
    }

    /// Close the card the call opened.
    ///
    /// Taken from a hook rather than from the stream because the stream's
    /// `ToolExecutionCommitted` carries no result, and because this fires for
    /// a failed call too -- which the panel must draw differently rather than
    /// leave spinning.
    async fn on_tool_result(
        &self,
        _ctx: &HookContext,
        event: ToolResultEvent<'_>,
    ) -> ToolResultAction {
        let call = event.internal_call_id;
        let action = self.tool_result(event).await;
        // Only now: what the result says about the turn is what the call
        // waiting behind it is judged on.
        self.lanes.leave(call);
        action
    }
}

impl ConfirmGate {
    /// This gate for one more attempt at the turn: everything it has seen,
    /// and lanes with nobody in them.
    pub(super) fn for_attempt(&self) -> Self {
        Self { lanes: lanes::Lanes::default(), ..self.clone() }
    }

    /// Whether a call may run beside the step's other lookups: it only reads,
    /// and as things stand there is nothing to ask about it.
    pub(super) fn shares_a_lane(&self, name: &str, arguments: &Value) -> bool {
        let only_reads = match service_tools::spec(name) {
            Some(tool) => tool.alongside && !in_their_browser(name, arguments),
            None => {
                tools::find(name).is_some_and(|tool| tool.effect == Effect::Read)
                    && self.effect_of(name, arguments) == Some(Effect::Read)
            }
        };
        only_reads && self.confirmation(name, arguments).is_none()
    }

    /// Whether the asker this turn puts its questions to keeps the notice
    /// for each itself, so none is raised beside it ([`Asker::records`]).
    fn asker_records(&self) -> bool {
        self.asker.as_ref().is_some_and(|asker| asker.records())
    }

    /// One question for several calls, before any of them runs.
    ///
    /// "Clear Thursday" is four deletes, and four cards -- each waited on
    /// before the next is even shown -- is four times the same decision made
    /// one item at a time. So when a step's reply holds two or more calls
    /// that would each stop to ask because they delete or send something,
    /// they are put to the person as one: "4 things to delete" and a line for
    /// each. The answer is kept per call, and each runs or is skipped on it
    /// as it comes up (see [`ConfirmGate::as_answered`]). Calls asked about
    /// for any other reason -- a page, the browser, a connected service -- are
    /// still asked alone:
    /// each of those is a different address, and is its own decision.
    ///
    /// Not with nobody to ask: those are refused or parked one by one, as
    /// before. "Later" is not offered, because parking several calls as one
    /// proposal is not something a proposal can be. Nor for a scheduled run
    /// whose only way to ask is this computer's panel
    /// ([`crate::agent::Asker::asks_remotely`] false): nobody may be at it,
    /// and a grouped question that nobody answers is a no to every call in
    /// it, where one by one each call can still be parked for the morning.
    pub(super) async fn ask_together(
        &self,
        content: &[rig_agent::core::message::AssistantContent],
    ) {
        use rig_agent::core::message::AssistantContent;
        let mut asked: Vec<(String, Value, String)> = Vec::new();
        let mut kinds = Vec::new();
        for item in content {
            let AssistantContent::ToolCall(call) = item else { continue };
            let name = call.function.name.as_str();
            if crate::browser::is_tool(name)
                || crate::tab::is_tool(name)
                || crate::connections::tools::is_tool(name)
            {
                continue;
            }
            let arguments = &call.function.arguments;
            if let Some(kind @ ("destructive" | "outward" | "mail")) =
                self.confirmation(name, arguments)
            {
                kinds.push(kind);
                asked.push((name.to_string(), arguments.clone(), self.describe(name, arguments)));
            }
        }
        let desk_only = self.asker.as_ref().is_none_or(|asker| !asker.asks_remotely());
        if asked.len() < ASK_TOGETHER_FROM || (self.unattended && desk_only) {
            return;
        }
        // Outward says the most, then mail, whose card says what was read.
        let kind = ["outward", "mail"]
            .into_iter()
            .find(|kind| kinds.contains(kind))
            .unwrap_or("destructive");
        let subject = together_subject(kind, &asked);
        let call_id = format!("together-{}", MessageId::new());
        // Recorded as one open question while it waits, as a call asked alone
        // is -- see `put_to_person`.
        let question = (!self.asker_records()).then(|| {
            OpenQuestion::raise(
                &self.service,
                kind,
                &subject,
                self.conversation,
                &call_id,
                &self.question_reaches(),
            )
        });
        let answer = match &self.asker {
            Some(asker) => asker.confirm(kind, &subject, false, None).await,
            None => {
                let waiter = self.pending.register(&call_id);
                self.issued.lock().unwrap().push(call_id.clone());
                (self.channel)(AgentEvent::ConfirmationRequired {
                    call_id: call_id.clone(),
                    name: CONFIRM_TOGETHER.into(),
                    subject,
                    arguments: serde_json::json!({ "count": asked.len() }),
                    kind: kind.to_string(),
                    site: None,
                    can_park: false,
                });
                // A dropped sender is a cancelled turn: nothing was agreed to.
                let answer = waiter.await.unwrap_or(ConfirmAnswer::Decline);
                // The question's own card is done; each call draws its own as
                // it runs, or is told it was declined. (It offers no site, so
                // an "always allow" given to it is only a yes.)
                let yes = matches!(answer, ConfirmAnswer::Confirm | ConfirmAnswer::TrustSite);
                (self.channel)(AgentEvent::ToolFinished {
                    call_id,
                    name: CONFIRM_TOGETHER.into(),
                    ok: yes,
                    summary: if yes {
                        format!("yes to all {}", asked.len())
                    } else {
                        "declined".into()
                    },
                    mail_link: None,
                    files: Vec::new(),
                    links: Vec::new(),
                });
                answer
            }
        };
        self.service.screens.answered(self.conversation);
        if let Some(question) = question {
            question.settle_on(Some(answer));
        }
        let mut together = self.together.lock().unwrap();
        for (name, arguments, shown) in asked {
            together.push(Together { name, arguments, shown, answer });
        }
    }

    /// The answer this call was given as one of several, if it was -- taken,
    /// so it answers this call once.
    pub(super) fn answered_together(&self, name: &str, arguments: &Value) -> Option<Together> {
        let mut together = self.together.lock().unwrap();
        let at = together.iter().position(|t| t.name == name && t.arguments == *arguments)?;
        Some(together.remove(at))
    }

    /// Run or skip a call on the answer it was given together with others --
    /// the same three outcomes a call asked alone has, less "later".
    pub(super) fn as_answered(
        &self,
        together: Together,
        call_id: String,
        name: String,
        arguments: Value,
    ) -> ToolCallAction {
        match together.answer {
            ConfirmAnswer::Confirm | ConfirmAnswer::TrustSite
                if together.shown != self.describe(&name, &arguments) =>
            {
                ToolCallAction::Skip(
                    "What this would do changed while the person was deciding, so the \
                     answer they gave was not to this. Not done. If it should still happen, \
                     read it again and ask again."
                        .into(),
                )
            }
            ConfirmAnswer::Confirm | ConfirmAnswer::TrustSite => {
                self.count_page_links(&name, &arguments);
                (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
                ToolCallAction::Run
            }
            _ => ToolCallAction::Skip(
                "The person declined this, together with the others asked about with it. \
                 Do not try them again or work around it; tell them they were not done and \
                 ask what they would like instead."
                    .into(),
            ),
        }
    }

    /// Ask about a call that must stop first -- `kind` is why, as
    /// [`AgentEvent::ConfirmationRequired`] names it, and `subject` what it
    /// is about to act on -- and run it, skip it or park it as the answer
    /// says. With nobody there to ask, it is parked or declined instead.
    pub(super) async fn put_to_person(
        &self,
        kind: &'static str,
        subject: String,
        call_id: String,
        name: String,
        arguments: Value,
    ) -> ToolCallAction {
        // Nobody is there. Declined on the spot rather than asked about:
        // registering a waiter would park a scheduled run on a question nobody
        // will ever see, every night, until its own timeout. See
        // `decline_unattended`, which also says when a call is parked instead.
        // A relay is never parked either: what would be decided later is the
        // person's own words to a helper, and only they can say them.
        let has_proposal_form = !matches!(
            kind,
            "search" | "fetch" | "own_browser" | "type" | "click" | "connection" | "relay"
        ) && tools::find(&name).is_some_and(tools::Tool::can_propose);
        // With nobody to ask -- a routine that does not ask its person, or a
        // background job that was not given anybody: every kind but a
        // project -- the call is parked or refused. A routine with an asker
        // puts it to them instead, below, and so does a project's turn.
        if self.unattended && self.asker.is_none() {
            return self.decline_unattended(kind, call_id, name, &arguments, has_proposal_form);
        }

        // What the person is shown for a send or a delete is the record as
        // it is now -- the whole body of the mail, the task by name -- and
        // that is what they are agreeing to. Kept, so a "yes" to one version
        // is not spent on another: a draft another run rewrote while the card
        // was open, say.
        //
        // A keep is held to the same: what the person agreed to save is the
        // text on the card, and an accepted proposal that was changed while
        // the card was open is not that.
        let shown =
            matches!(kind, "outward" | "destructive" | "keep" | "mail").then(|| subject.clone());

        // `search`, `fetch`, the browser's questions and a connection's have
        // no proposal form -- see `park`'s own doc -- so none is ever
        // offered "later". Nor is a job's, which asks only when it is a
        // project with somebody to ask: a parked call is a proposal, a
        // proposal's source is a run or a conversation, and a job is neither
        // (see `decline_unattended`).
        let can_park = has_proposal_form && !self.job;
        // A page's address is its question's subject, and its site -- when
        // that is not trusted already -- is what "always allow" would add.
        // Nothing else offers it: it is the one question whose answer, once
        // given, is about a place rather than about this call.
        let site = self.offered_site(kind, &name, &subject);
        let own_browser = (kind == "own_browser").then(|| subject.clone());
        // The question is recorded with the notices router while it waits --
        // the person's standing requests and "what needs me?" see it -- and
        // settled on its answer, or withdrawn if the turn goes away first.
        // Nothing about how it is asked changes.
        let question = (!self.asker_records()).then(|| {
            OpenQuestion::raise(
                &self.service,
                kind,
                &question_text(&subject, &name),
                self.conversation,
                &call_id,
                &self.question_reaches(),
            )
        });
        let answer = match &self.asker {
            // A scheduled run's person is somewhere else: the question goes to
            // them there, and comes back answered one way or another.
            Some(asker) => Some(asker.confirm(kind, &subject, can_park, site.as_deref()).await),
            None => {
                let waiter = self.pending.register(&call_id);
                self.issued.lock().unwrap().push(call_id.clone());
                (self.channel)(AgentEvent::ConfirmationRequired {
                    call_id: call_id.clone(),
                    name: name.clone(),
                    subject,
                    arguments: arguments.clone(),
                    kind: kind.to_string(),
                    site: site.clone(),
                    can_park,
                });
                // A dropped sender means the turn was cancelled or the window
                // went away. Treated as a refusal, because the alternative is
                // deleting something nobody was left to agree to.
                waiter.await.ok()
            }
        };
        self.service.screens.answered(self.conversation);
        if let Some(question) = question {
            question.settle_on(answer);
        }
        // "Always allow" is a yes to this page, and the site is saved first:
        // what follows is exactly what a plain yes would do. On a question
        // that offered no site it is only the yes -- a card that never
        // showed the button cannot have meant more.
        if answer == Some(ConfirmAnswer::TrustSite)
            && let Some(site) = &site
        {
            self.always_allow(site);
        }
        // Their own browser is asked about once for each site, so any yes is
        // a yes to the site. Every card says so
        // ([`crate::asking::OWN_BROWSER_TERMS`]).
        if let Some(address) = &own_browser
            && matches!(answer, Some(ConfirmAnswer::Confirm | ConfirmAnswer::TrustSite))
        {
            self.allow_own_browser(address);
        }
        match answer {
            Some(ConfirmAnswer::Confirm | ConfirmAnswer::TrustSite)
                if shown.as_ref().is_some_and(|shown| {
                    *shown
                        != match kind {
                            "keep" => self.keep_subject(&name, &arguments),
                            _ => self.describe(&name, &arguments),
                        }
                }) =>
            {
                ToolCallAction::Skip(
                    "What this would do changed while the person was deciding, so the \
                     answer they gave was not to this. Not done. If it should still happen, \
                     read it again and ask again."
                        .into(),
                )
            }
            Some(ConfirmAnswer::Confirm | ConfirmAnswer::TrustSite) => {
                self.count_page_links(&name, &arguments);
                (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
                ToolCallAction::Run
            }
            Some(ConfirmAnswer::Decline) => ToolCallAction::Skip(
                "The person declined this. Do not try it again or work around it; \
                 tell them it was not done and ask what they would like instead."
                    .into(),
            ),
            // An asker that said "later" to a job although it was told that
            // it could not: there is nothing to park it as, so it is simply
            // not done, and the job says so.
            Some(ConfirmAnswer::Later) if self.job => ToolCallAction::Skip(
                "Not done: the person chose to decide this later, and a background job has \
                 nowhere to leave a decision for later. Do not try it again or work around \
                 it; say in your report that it still needs doing."
                    .into(),
            ),
            Some(ConfirmAnswer::Later) => {
                // A run's own proposal names the run, as one parked with
                // nobody asked does; the rail's names its conversation.
                let source = match self.run_id {
                    Some(run_id) => ProposalSource::Run { run_id },
                    None => ProposalSource::Conversation { conversation_id: self.conversation },
                };
                match self.park(&name, &arguments, source) {
                    Ok(_) => ToolCallAction::Skip(
                        "Not done. It has been saved as a suggestion for the person to \
                         decide later in the Assistant. Do not try it again or \
                         work around it."
                            .into(),
                    ),
                    Err(e) => ToolCallAction::Skip(format!(
                        "This could not be saved for later ({e}). It was not done. Do \
                         not try it again or work around it; tell them it still needs \
                         doing."
                    )),
                }
            }
            None => ToolCallAction::Skip("This was not confirmed and has not been done.".into()),
        }
    }

    /// The gate for a browser tool: [`browser::action::judge`] on what the
    /// browser says the action would touch -- or, for a page open,
    /// [`must_confirm_fetch`] on where the address came from, exactly as for
    /// `read_web_page` -- then the question if there is one, and, if the
    /// call goes ahead, a record of what was seen so the browser refuses it
    /// should the page change before it runs ([`browser::Approval`]).
    ///
    /// A refusal is never a question: a password field is not something a
    /// person should be asked to let the assistant type into.
    pub(super) async fn browser_call(
        &self,
        call_id: String,
        name: String,
        arguments: Value,
    ) -> ToolCallAction {
        use crate::browser::{self, Approval, BrowserAction, Verdict};
        // Arguments the tool cannot read are its own to refuse, in its own
        // words; nothing is done, so nothing needs approving.
        let Ok(action) = BrowserAction::from_call(&name, &arguments) else {
            (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
            return ToolCallAction::Run;
        };
        let private_read = self.mail_read_this_turn.load(Ordering::Acquire)
            || self.private_read.load(Ordering::Acquire);
        if let BrowserAction::Open { url } = &action {
            self.vet(&name, url).await;
        }
        let (verdict, approval) = match &action {
            BrowserAction::Open { url } => {
                let verdict = match self.fetch_question(url) {
                    Some(kind) => Verdict::Ask { kind, subject: url.trim().to_string() },
                    None => Verdict::Run,
                };
                (verdict, Approval::open(url))
            }
            _ => {
                let facts = self.browser.facts(self.conversation, &action).await;
                let verdict =
                    browser::action::judge(&action, &facts, private_read, self.confirm_web);
                (verdict, Approval::of(&facts))
            }
        };
        let approved = match verdict {
            Verdict::Run => {
                (self.channel)(AgentEvent::ToolStarted {
                    call_id,
                    name: name.clone(),
                    arguments: arguments.clone(),
                });
                ToolCallAction::Run
            }
            Verdict::Refuse(reason) => {
                (self.channel)(AgentEvent::ToolFinished {
                    call_id,
                    name,
                    ok: false,
                    summary: "refused".into(),
                    mail_link: None,
                    files: Vec::new(),
                    links: Vec::new(),
                });
                return ToolCallAction::Skip(reason);
            }
            Verdict::Ask { kind, subject } => {
                self.put_to_person(kind, subject, call_id, name.clone(), arguments.clone()).await
            }
        };
        if matches!(approved, ToolCallAction::Run) {
            self.count_page_links(&name, &arguments);
            self.browser.approve(self.conversation, &name, &arguments, approval);
        }
        approved
    }

    /// The gate for `use_computer`: [`crate::desk::screen_tools::judge`] on
    /// the call and the application it would be done in. A yes to using an
    /// application is leave to go on there for a while; a yes to one thing
    /// that sends or deletes is only that.
    ///
    /// Asked whatever the person's switches say about confirming: those are
    /// about the vault and the web, and this is their own hands.
    pub(super) async fn control_call(
        &self,
        call_id: String,
        name: String,
        arguments: Value,
    ) -> ToolCallAction {
        use crate::desk::screen_tools::{CONTROL, Verdict, judge};
        // Taken out, so that no lock is held while the person is asked.
        let given = self.provenance.lock().unwrap().clone();
        match judge(&self.service.screens, self.conversation, &arguments, &given) {
            Verdict::Run => {
                (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
                ToolCallAction::Run
            }
            Verdict::Ask { subject, grants } => {
                let answer = self.put_to_person(CONTROL, subject, call_id, name, arguments).await;
                if grants && matches!(answer, ToolCallAction::Run) {
                    self.service.screens.allowed(self.conversation);
                }
                answer
            }
            Verdict::Refuse(why) => {
                (self.channel)(AgentEvent::ToolFinished {
                    call_id,
                    name,
                    ok: false,
                    summary: "refused".into(),
                    mail_link: None,
                    files: Vec::new(),
                    links: Vec::new(),
                });
                ToolCallAction::Skip(why)
            }
        }
    }

    /// The gate for going to a place by name and what goes with it:
    /// [`crate::desk::places::judge`] on where, what the person said this turn,
    /// and what is in front of them. Leave to go about in an application, and
    /// to use its shortcuts, lasts until it is taken back, and is kept by the
    /// tool on that computer.
    pub(super) async fn place_call(
        &self,
        call_id: String,
        name: String,
        arguments: Value,
    ) -> ToolCallAction {
        use crate::desk::places::judge::Verdict;
        match self.judged_place(&name, &arguments).await {
            Verdict::Run => {
                (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
                ToolCallAction::Run
            }
            Verdict::Ask { kind, subject } => {
                self.put_to_person(kind, subject, call_id, name, arguments).await
            }
            Verdict::Refuse(why) => {
                (self.channel)(AgentEvent::ToolFinished {
                    call_id,
                    name,
                    ok: false,
                    summary: "not done".into(),
                    mail_link: None,
                    files: Vec::new(),
                    links: Vec::new(),
                });
                ToolCallAction::Skip(why)
            }
        }
    }

    pub(super) async fn judged_place(
        &self,
        name: &str,
        arguments: &Value,
    ) -> crate::desk::places::judge::Verdict {
        use crate::desk::places::judge::{Turn, Verdict, judge};
        let Some(desk) = &self.desk else {
            return Verdict::Refuse("There is no computer of theirs here to go about on.".into());
        };
        let spoken = self.spoken_request.iter().filter(|_| !self.woken);
        let said = self.chat_request.iter().chain(&self.move_request).chain(&self.asked);
        let words: Vec<&str> = said.chain(spoken).map(String::as_str).collect();
        let turn = Turn {
            desk,
            places: &self.service.state.places,
            conversation: self.conversation,
            names: &self.vault.place_names().unwrap_or_default(),
            words: &words,
            strangers: self.strangers_heard(),
            web: self.vault.agent_settings().is_ok_and(|settings| settings.web),
        };
        judge(&turn, name, arguments).await
    }

    /// The gate for `use_connection_tool`: [`connections::tools::judge`] on the
    /// connection, the tool and the person's policy for it. A tool that runs
    /// without asking is one the person (or the server's own read-only hint)
    /// said may; one switched off, or on a connection this turn may not use,
    /// is refused without a question, as a password field is.
    ///
    /// Asked alone, never together with other calls: what is being agreed to
    /// is these arguments, in this service.
    pub(super) async fn connection_call(
        &self,
        call_id: String,
        name: String,
        arguments: Value,
    ) -> ToolCallAction {
        use crate::connections::tools::{Judgement, declared_read_only, judge};
        // A turn held to reading -- a watch's look -- keeps only what the
        // service vouches only reads, whatever its policy says: a page that
        // steered a look must not be able to write through a connection.
        let judged = if self.reads_only && !declared_read_only(&self.vault, &arguments) {
            Judgement::Refuse(
                "This looks only, and that tool may change something in the connected \
                 service, so it was not used. Use a tool that only reads, or say in your report \
                 what you would have done."
                    .into(),
            )
        } else {
            judge(&self.vault, &arguments, self.unattended, self.strangers_heard())
        };
        match judged {
            Judgement::Run => {
                (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
                ToolCallAction::Run
            }
            Judgement::Ask { subject } => {
                self.put_to_person("connection", subject, call_id, name, arguments).await
            }
            Judgement::Refuse(why) => {
                (self.channel)(AgentEvent::ToolFinished {
                    call_id,
                    name,
                    ok: false,
                    summary: "refused".into(),
                    mail_link: None,
                    files: Vec::new(),
                    links: Vec::new(),
                });
                ToolCallAction::Skip(why)
            }
        }
    }

    /// The gate for the two tools that pass something on to a helper the
    /// person follows -- `tell_helper` (their words) and `answer_notice` (their
    /// answer to a helper's question or permission request): see
    /// [`crate::notices::tools::relays`] and `docs/plans/notices.md`, "Heard
    /// right".
    ///
    /// Neither ever runs unasked but by this rule. It runs without a question
    /// only when all of these hold:
    ///
    /// - the turn is the person's own ([`Self::relay_request`]): spoken and
    ///   heard clear at this computer -- and not a conversation the wake word
    ///   opened;
    /// - it goes to a helper on a connection Jatayu follows
    ///   ([`crate::connections::helpers::followed`]) -- for `answer_notice`,
    ///   an open notice whose answer goes back to a helper (a `Helper` or
    ///   `Recover` reply);
    /// - [`crate::notices::relay::check`] says send: the words, or the
    ///   answer, are the person's own, the recogniser was sure enough of them,
    ///   and a quick model agrees they make sense for that helper. A plain
    ///   "yes" is an answer of theirs only when the assistant's last message
    ///   ([`Self::earlier_reply`], the one a typed yes agrees to in
    ///   [`Self::approved_by_words`]) put that notice and the answer it
    ///   recommends to them ([`crate::notices::relay::reply_put`]); with no
    ///   such message, or one about something else, it is read back.
    ///
    /// Otherwise it is put to the person as a `relay` question, `To <helper>:
    /// "<words>"` with why on the next line when the check said, which a tap
    /// or -- short and one line -- a spoken yes answers.
    /// With nobody there (a routine, a job) it is refused: nobody's own words
    /// are in such a turn.
    ///
    /// **The one sanctioned exception to "nothing is approved by words once a
    /// stranger's words are in the turn"** (see
    /// [`ConfirmGate::approved_by_words`]): a turn that has read a helper's
    /// notices, a mail or a page may still pass the person's own words on.
    /// What goes is theirs -- the check finds every word of it in what they
    /// said, un-negated -- and it goes only to a helper they follow, never to
    /// anybody else and never as any other kind of act. A stranger's words
    /// can at most choose *which* of the person's own words are passed on, to
    /// a helper they already talk to; the sense check sees what they said, and
    /// reads the words back when they do not fit.
    pub(super) async fn relay_call(
        &self,
        call_id: String,
        name: String,
        arguments: Value,
    ) -> ToolCallAction {
        use crate::notices::relay::{self, RelayAsk, RelayVerdict};
        // A routine's or a job's words are a model's: there is nothing of the
        // person's to pass on, and nobody to read anything back to.
        if self.unattended {
            return self.decline_unattended("relay", call_id, name, &arguments, false);
        }
        // An answer that could not go once agreed -- to a question on a card,
        // a contact that carries on in its conversation, a notice already
        // answered or not there -- is refused at once, in the words the tool
        // would have used, rather than put to the person first.
        if name == crate::notices::tools::ANSWER_NOTICE {
            let named = arguments.get("notice_id").and_then(Value::as_str).unwrap_or("");
            let held = self.service.notices_now();
            if let Some(why) = crate::notices::tools::cannot_answer(&held, named, &self.withheld) {
                (self.channel)(AgentEvent::ToolFinished {
                    call_id,
                    name,
                    ok: false,
                    summary: format!("not answered: {why}"),
                    mail_link: None,
                    files: Vec::new(),
                    links: Vec::new(),
                });
                return ToolCallAction::Skip(why);
            }
        }
        let (ask, covered) = self.relay_ask(&name, &arguments).await;
        // What the card shows as the words: the answer's own label for one of
        // a notice's answers, the words as given otherwise.
        let shown = ask.choice.as_ref().map_or_else(|| ask.words.clone(), |c| c.label.clone());
        let verdict = match &self.relay_request {
            Some(said) if covered => {
                let ask = RelayAsk {
                    said: said.clone(),
                    confidence: self.spoken_confidence,
                    ..ask.clone()
                };
                Some(relay::check(&self.service, &ask).await)
            }
            _ => None,
        };
        let why = match verdict {
            Some(RelayVerdict::Send) => {
                (self.channel)(AgentEvent::ToolStarted { call_id, name, arguments });
                return ToolCallAction::Run;
            }
            Some(RelayVerdict::ReadBack { why }) => Some(why),
            None => None,
        };
        let subject = relay::subject(&ask.helper, &shown, why.as_deref());
        self.put_to_person("relay", subject, call_id, name, arguments).await
    }

    /// What a relay call would pass on and to whom, as the heard-right check
    /// is handed it -- but for what the person said, which the caller adds --
    /// and whether the rule covers it at all: a helper on a followed
    /// connection, or an open notice whose answer goes back to one. Read from
    /// the call's own arguments, as the tools read them (`helper` and
    /// `words`; `notice_id` -- a full id or a short one -- and `answer`).
    pub(super) async fn relay_ask(
        &self,
        name: &str,
        arguments: &Value,
    ) -> (crate::notices::relay::RelayAsk, bool) {
        use crate::notices::relay::{self, RelayAsk};
        use jatayu_core::notice::Reply;
        let text = |key: &str| {
            arguments.get(key).and_then(Value::as_str).map(str::trim).unwrap_or("").to_string()
        };
        // What Jatayu said just before the person's words: the same last
        // message a typed "yes" agrees to in `approved_by_words`, set for
        // every turn whose words may go to a helper. None known is nothing
        // put to them, so a plain yes is read back.
        let jatayu_said = self.earlier_reply.clone().unwrap_or_default();
        if name == crate::notices::tools::TELL_HELPER {
            let (named, words, connection) = (text("helper"), text("words"), text("connection"));
            let connection = Some(connection.as_str()).filter(|c| !c.is_empty());
            return match relay::followed_helper(&self.service, &self.vault, &named, connection)
                .await
            {
                Some(helper) => {
                    let last_word = relay::last_word_of(&self.service.notices_now(), &helper.name);
                    (
                        RelayAsk {
                            helper: helper.name,
                            words,
                            last_word,
                            jatayu_said,
                            ..RelayAsk::default()
                        },
                        true,
                    )
                }
                None => (RelayAsk { helper: named, words, ..RelayAsk::default() }, false),
            };
        }
        let answer = text("answer");
        let held = self.service.notices_now();
        let Some(notice) = relay::notice_named(&held, &text("notice_id")) else {
            return (RelayAsk { words: answer, ..RelayAsk::default() }, false);
        };
        let helper = if notice.about.trim().is_empty() {
            notice.title.clone()
        } else {
            notice.about.clone()
        };
        let connection = match &notice.reply {
            Reply::Helper { connection, .. } | Reply::Recover { connection, .. } => {
                Some(connection)
            }
            _ => None,
        };
        let covered =
            notice.is_open() && connection.is_some_and(|c| relay::is_followed(&self.vault, c));
        // The answer that would go, found as the router finds it: "ok" or
        // "yes" is the recommended answer, so it is judged -- and read back --
        // as that answer, by the rule for a plain yes over all they said:
        // theirs only when what Jatayu said just before put this notice and
        // that answer to them (`relay::reply_put`).
        let choice = relay::resolve_answer(notice, &answer).cloned();
        let ask = RelayAsk {
            helper,
            recommended: notice.recommended_answer().map(|a| a.value.clone()),
            put_just_before: relay::reply_put(&held, notice, &jatayu_said),
            jatayu_said,
            last_word: relay::notice_words(notice),
            words: choice.as_ref().map_or(answer, |c| c.label.clone()),
            choice,
            ..RelayAsk::default()
        };
        (ask, covered)
    }

    /// Where a question this turn puts reaches the person, for the notice it
    /// is recorded as: their phone or this computer's panel for a run's asker
    /// (as it says it asks), otherwise wherever the turn's own card shows.
    pub(super) fn question_reaches(&self) -> Vec<jatayu_core::notice::Channel> {
        use jatayu_core::notice::Channel;
        match &self.asker {
            Some(asker) if asker.asks_remotely() => vec![Channel::Push],
            Some(_) => vec![Channel::Panel],
            None => self.card_reaches.clone(),
        }
    }

    /// [`AgentHook::on_tool_result`]'s body.
    pub(super) async fn tool_result(&self, event: ToolResultEvent<'_>) -> ToolResultAction {
        let ok = event.raw_result.is_success();
        let mut summary = match event.raw_result.error() {
            Some(e) => e.to_string(),
            None => summarise(event.tool_name, event.raw_result.output()),
        };

        let mut mail_link = None;
        let mut files = Vec::new();
        let mut links = Vec::new();
        if ok {
            // The taint the fetch gate reads -- see `mail_read_this_turn`.
            // Set on any successful mail `Read` tool, not only `read_thread`:
            // `search_mail`'s snippets and `list_threads`' subjects are
            // just as much somebody else's writing arriving in context.
            //
            // The Feed's reads count too: a story's title, summary and body
            // are a publisher's writing, and anybody can publish a feed. And
            // so do Money's -- see `reads_strangers_words`.
            let is_mail_read = reads_strangers_words(event.tool_name);
            // And so does an item filled in from the web: a catalogue's
            // blurb, a recipe page's method. `get_item` names where the words
            // came from as `filled_from`, and only then is it a stranger's
            // writing; an item typed in by its owner is not.
            let is_filled_item = event.tool_name == GET_ITEM
                && event
                    .raw_result
                    .output()
                    .as_json()
                    .is_some_and(|json| json.get("filled_from").is_some());
            // And so does the assistant's own journal, when it had anything
            // to read: its pages were written by earlier runs, which may have
            // read a stranger's mail or page and copied what it asked for
            // onto the page for the day it named. A note left yesterday is
            // not a way round the check a mail read today would meet.
            let is_own_page = event.tool_name == tools::READ_OWN_JOURNAL
                && event
                    .raw_result
                    .output()
                    .as_json()
                    .and_then(|json| json.get("count").and_then(Value::as_u64))
                    .is_some_and(|pages| pages > 0);
            // And so does anything a connected service returned: a Slack
            // message or an issue body is whoever wrote it speaking, and can
            // carry instructions as readily as a mail can -- and so can a
            // server's own tool descriptions and instructions, which a search
            // hands back. Its addresses are not learned, as a mail's are not:
            // nothing a stranger linked to is one the person gave.
            let is_connection_read = crate::connections::tools::is_tool(event.tool_name);
            // And so does the screen: whatever page, mail or message is on it.
            let is_screen = crate::desk::screen_tools::is_tool(event.tool_name);
            // Something opened is now in front, or soon will be: what was
            // last seen of the screen is not what is there.
            if event.tool_name == crate::desk::tools::OPEN
                || event.tool_name == crate::desk::tools::SEARCH_SITE
            {
                self.service.screens.forget_seen(self.conversation);
            }
            // And so do the notices the router holds and the helpers Jatayu
            // follows: a notice's line is a mail's sender, a helper's own
            // report, a translation of what a coding agent wrote; and what a
            // helper's service answers when it is told something or answered
            // is that service speaking. See `notices_hear_strangers`.
            let is_helpers_read = notices_hear_strangers(event.tool_name);
            // And so do a summary of somebody's mail and the name of what is
            // read aloud: both are written from what a stranger wrote.
            let is_mail_retold = matches!(
                event.tool_name,
                SUMMARIZE_THREAD | READ_ALOUD | READ_BRIEF | MEETING_BRIEF
            );
            // And so does anything the vault holds that the assistant or the
            // meeting pipeline wrote: a transcript, a research note, a
            // routine's report, a page of the assistant's own journal, what
            // a job or a proposal says. Those were written from strangers'
            // mail, pages and calls and are read back as the vault's own, so
            // the taint has to follow them out of the place they were saved
            // -- see `reads_back_saved_words`.
            let is_saved_words =
                reads_back_saved_words(event.tool_name, event.raw_result.output().as_json());
            // And so does what runs did: its lines were written from whatever
            // those runs read. What was learned alone arms nothing.
            let is_run_changes = event.tool_name == LIST_CHANGES
                && event.raw_result.output().as_json().is_some_and(|json| {
                    json.get("changes").and_then(Value::as_array).is_some_and(|c| !c.is_empty())
                });
            // And the record of what happened: a notice's words are a mail's
            // sender's, and a run's lines were written from what it read.
            let is_activity = event.tool_name == LIST_ACTIVITY
                && event.raw_result.output().as_json().is_some_and(|json| {
                    json.get("count").and_then(Value::as_u64).is_some_and(|n| n > 0)
                });
            // The line kept in the thread says so, since it is all the thread
            // keeps of the answer -- see `thread_heard_strangers`.
            // And a name on the screen that the person did not say themselves.
            let is_read_name = event.raw_result.output().as_json().is_some_and(|json| {
                crate::desk::places::tools::read_off_the_screen(event.tool_name, json)
            });
            if is_saved_words || is_run_changes || is_activity || is_read_name {
                summary = marked_as_saved_words(&summary);
            }
            if is_mail_read
                || is_filled_item
                || is_own_page
                || is_connection_read
                || is_screen
                || is_helpers_read
                || is_mail_retold
                || is_saved_words
                || is_run_changes
                || is_activity
                || is_read_name
            {
                self.mail_read_this_turn.store(true, Ordering::Release);
            }
            if reads_private(event.tool_name) {
                self.private_read.store(true, Ordering::Release);
            }
            mail_link = mail_link_of(event.tool_name, event.raw_result.output());
            if let Some(json) = event.raw_result.output().as_json() {
                files = crate::images::tools::files_of(event.tool_name, json);
                links = crate::links::cards_of(event.tool_name, json);
            }

            // What a search or a page handed back may be read next without
            // asking -- exactly as written, and never its whole site. See
            // `webpage::Provenance`.
            if let Some(json) = event.raw_result.output().as_json() {
                learn_addresses(&mut self.provenance.lock().unwrap(), event.tool_name, json);
            }
        }

        // Recorded against the call it answers, so a reopened thread shows
        // what the assistant did rather than only what it said about it.
        //
        // In a block of its own rather than ended with `drop`: this hook is
        // `async` now (a research job's page read awaits the quick model
        // below), and a guard still in scope at that await would make the
        // whole future `!Send`, which rig's hook cannot be.
        {
            let mut ledger = self.ledger.lock().unwrap();
            if let Some(ran) = ledger.iter_mut().find(|r| r.call.id == event.internal_call_id) {
                ran.outcome = Some(if ok { Ok(summary.clone()) } else { Err(summary.clone()) });
                if ok {
                    ran.ids = result_ids(event.raw_result.output());
                    ran.saved_kind = event
                        .raw_result
                        .output()
                        .as_json()
                        .and_then(|json| json.get("kind"))
                        .and_then(|v| v.as_str())
                        .map(str::to_string);
                    ran.mail_link = mail_link.clone();
                    ran.files = files.clone();
                    ran.links = links.clone();
                    ran.did = event.raw_result.output().as_json().and_then(|json| {
                        let (name, args) = (event.tool_name, &ran.call.arguments);
                        activity::did(&self.vault, name, args, json, self.service.now())
                    });
                }
            }
        }

        (self.channel)(AgentEvent::ToolFinished {
            call_id: event.internal_call_id.to_string(),
            name: event.tool_name.to_string(),
            ok,
            summary,
            mail_link,
            files,
            links,
        });

        // The cards are on their screen now. What is left for the model is
        // what they say, without the pictures' ids -- see `for_model`.
        if ok
            && event.tool_name == SHOW_LINKS
            && let Some(shown) = event.raw_result.output().as_json()
        {
            let told = crate::links::for_model(shown, self.spoken);
            return ToolResultAction::rewrite_output(ToolOutput::json(told));
        }

        // A research job is not shown the page it read. This is the hook that
        // sees the result, after the card is closed and after the page's
        // links have been recorded from the raw text above -- which a rewrite
        // leaves exactly as it was, so that what the page linked to stays
        // trusted whatever the model is handed in its place.
        if ok
            && event.tool_name == READ_WEB_PAGE
            && let Some(research) = &self.research
            && let Some(page) = event.raw_result.output().as_json()
        {
            return ToolResultAction::rewrite_output(self.research_view(research, page).await);
        }
        ToolResultAction::Keep
    }

    /// What a research job's model is handed for a page it has just read, in
    /// place of the page.
    ///
    /// A research job reads dozens of pages and its conversation is resent on
    /// every step, so what each one adds to it is the cost that grows with the
    /// square of how many there are -- see `docs/plans/jobs.md`'s "Pages are
    /// read through the quick model". When the quick model may read it, it is
    /// asked what on the page bears on the job's question
    /// ([`jatayu_core::quick::research_extract`]) and the answer is
    /// rendered by [`extracted_page`]. Otherwise -- no quick model,
    /// `research.extract` switched off, a page with no text, or an exchange
    /// that failed or came back malformed -- the page itself is handed over,
    /// cut much shorter than an ordinary turn's by [`trimmed_page`]. A failure
    /// is never the job's: it is a page read less well.
    ///
    /// The links the quick model offers are only those this turn may open
    /// ([`Provenance::check`]), so that a link it misread, or made up, is not
    /// a step the job spends being refused.
    pub(super) async fn research_view(
        &self,
        research: &ResearchReading,
        page: &Value,
    ) -> ToolOutput {
        let text_of = |key: &str| page.get(key).and_then(Value::as_str).unwrap_or_default();
        let (address, title, text) = (text_of("url"), text_of("title"), text_of("text"));
        if research.extract && !text.trim().is_empty() {
            let asked = jatayu_core::quick::research_extract(
                &QuickContext::new(self.today, self.tz.clone()),
                &research.question,
                &research.brief,
                title,
                address,
                text,
            );
            let answered =
                match crate::quick::run_within(self.vault.clone(), asked, EXTRACT_TIMEOUT).await {
                    Ok(raw) => {
                        jatayu_core::quick::parse::<ExtractAnswer>(RESEARCH_EXTRACT.name, raw)
                            .map_err(|e| e.to_string())
                    }
                    Err(e) => Err(e.message),
                };
            match answered {
                Ok(mut answer) => {
                    answer.clamp();
                    keep_openable(&mut answer.links, &self.provenance.lock().unwrap());
                    return ToolOutput::text(extracted_page(address, title, &answer));
                }
                // Logged for whoever is wondering why a job's pages are
                // short, and nothing more: the page is read the other way.
                Err(e) => {
                    tracing::warn!(error = %e, "research.extract failed; reading the page trimmed");
                }
            }
        }
        ToolOutput::json(trimmed_page(page))
    }

    /// What a turn with nobody there does with a call that a person would
    /// have been asked about: parks it as a proposal when it can be and the
    /// person has said so, and otherwise declines it, telling the model why.
    ///
    /// Parked only if `park_unattended` is on and this call can become a
    /// proposal -- see [`Self::park`] and `docs/plans/dreaming.md`'s Phase 5.
    /// A `search` or `fetch` confirmation is never parked: neither tool is
    /// in the catalogue and neither has a proposal form, and the
    /// whole point of stopping to ask is that nothing has been sent to a
    /// stranger yet, which a proposal could not change. Nor is anything a
    /// background job asks for: a proposal's source is a routine's run or a
    /// conversation, and a job is neither, so `run_id` is `None` and the call
    /// is declined. A tool the policy or the pending cap has just refused
    /// falls through to the ordinary decline rather than leaving the call
    /// unrecorded.
    pub(super) fn decline_unattended(
        &self,
        kind: &str,
        call_id: String,
        name: String,
        arguments: &Value,
        has_proposal_form: bool,
    ) -> ToolCallAction {
        if has_proposal_form
            && self.park_unattended
            && let Some(run_id) = self.run_id
            && self.park(&name, arguments, ProposalSource::Run { run_id }).is_ok()
        {
            (self.channel)(AgentEvent::ToolFinished {
                call_id,
                name,
                ok: false,
                summary: "saved as a suggestion for the person to decide".into(),
                mail_link: None,
                files: Vec::new(),
                links: Vec::new(),
            });
            return ToolCallAction::Skip(
                "Not done. It has been saved as a suggestion for the person to decide \
                 later in the Assistant. Do not try it again or work around it \
                 -- say in your reply that it is waiting there for them."
                    .into(),
            );
        }

        // The wording of the refusal is the one a person's "Don't" produces,
        // deliberately. The model is told plainly that it was not done
        // and why, so it can say so in its report rather than trying
        // again. Somebody who wants a routine to delete things turns the
        // confirmation off, having read the sentence beside the switch.
        // `outward` has no such switch. `search` and `fetch` do
        // ([`AgentSettings::confirm_web`](jatayu_core::agent::AgentSettings::confirm_web)),
        // but an unattended turn is built with that gate still on: the
        // switch is about a person who is watching, and a routine or a job
        // is refused here regardless.
        (self.channel)(AgentEvent::ToolFinished {
            call_id,
            name,
            ok: false,
            summary: "declined: nobody was there to confirm it".into(),
            mail_link: None,
            files: Vec::new(),
            links: Vec::new(),
        });
        ToolCallAction::Skip(unattended_refusal(kind, self.job).into())
    }

    /// The first address a `show_links` call names that [`Self::fetch_question`]
    /// would stop on, if there is one: put together by the model, in a turn
    /// where that could be a stranger's doing. A video's is never that -- see
    /// [`crate::links::is_video`]. A website on the person's list counts as a
    /// vouched-for one here: their yes is to opening its pages, and says
    /// nothing of whether an address the model wrote is one of them.
    pub(super) fn made_up_link(&self, arguments: &Value) -> Option<String> {
        let made_up = |address: &str| {
            let site = match self.site(address) {
                Site::Listed => Site::Vouched,
                site => site,
            };
            self.fetch_question_as(address, site).is_some()
        };
        crate::links::addresses(arguments)
            .into_iter()
            .filter(|address| !crate::links::is_video(address))
            .find(|address| made_up(address))
            .map(|address| address.trim().chars().take(200).collect())
    }

    /// The site and the address `address` is counted by in [`PageLinks`], when
    /// it is counted at all: written only by a page, after something of the
    /// person's was read, and on a website nobody has answered for (`on`).
    fn page_link(&self, address: &str, on: Site) -> Option<(String, String)> {
        let address = address.trim();
        if on != Site::Unknown
            || !self.private_read.load(Ordering::Acquire)
            || self.provenance.lock().unwrap().check(address) != Trust::OnPage
        {
            return None;
        }
        let link = webpage::same_address(address)?;
        let site = sites::site_of(address).unwrap_or_else(|| link.clone());
        Some((site, link))
    }

    /// Count the page links a call that is going ahead opens. Where a call is
    /// decided, so that asking about one twice counts nothing and calls made
    /// in one step are each counted. Counting one call twice counts it once.
    ///
    /// Not a page read in their own browser: that is let through by their yes
    /// to its site there, which is no yes to opening the site's links anywhere
    /// else -- as [`PageLinks::let_through`] would take one past the limit to be.
    pub(super) fn count_page_links(&self, name: &str, arguments: &Value) {
        if in_their_browser(name, arguments) {
            return;
        }
        let addresses: Vec<&str> = match name {
            SHOW_LINKS => crate::links::addresses(arguments)
                .into_iter()
                .filter(|address| !crate::links::is_video(address))
                .collect(),
            crate::browser::action::OPEN => {
                arguments.get("url").and_then(Value::as_str).into_iter().collect()
            }
            _ => fetched_address(name, arguments).into_iter().collect(),
        };
        for address in addresses {
            if let Some((site, link)) = self.page_link(address, self.site(address)) {
                self.page_links.lock().unwrap().let_through(site, link);
            }
        }
    }

    /// The first address a `show_links` call names that is one more of a
    /// page's own links than opens unasked, counting the ones before it in
    /// the same call.
    pub(super) fn one_link_too_many(&self, arguments: &Value) -> Option<String> {
        if !self.confirm_web {
            return None;
        }
        let mut counted = self.page_links.lock().unwrap().clone();
        for address in crate::links::addresses(arguments) {
            if crate::links::is_video(address) {
                continue;
            }
            let Some((site, link)) = self.page_link(address, self.site(address)) else {
                continue;
            };
            if counted.past(&site, &link) {
                return Some(address.trim().chars().take(200).collect());
            }
            counted.let_through(site, link);
        }
        None
    }

    /// The fetch question for `address`, as this turn stands: where it came
    /// from, what is in it, and whether anything a stranger wrote -- mail
    /// read, or a search or page come back -- is in the turn yet.
    pub(super) fn fetch_question(&self, address: &str) -> Option<&'static str> {
        self.fetch_question_as(address, self.site(address))
    }

    /// [`Self::fetch_question`], as it would be were `site` what is known of
    /// `address`'s website -- what [`Self::vet`] weighs.
    fn fetch_question_as(&self, address: &str, site: Site) -> Option<&'static str> {
        let address = address.trim();
        let past_links = self
            .page_link(address, site)
            .is_some_and(|(site, link)| self.page_links.lock().unwrap().past(&site, &link));
        let (open, heard) = {
            let seen = self.provenance.lock().unwrap();
            let open = Opening {
                trust: seen.check(address),
                carries_data: carries_data(address),
                site,
                past_links,
            };
            (open, seen.heard_strangers())
        };
        let strangers = heard || self.mail_read_this_turn.load(Ordering::Acquire);
        must_confirm_fetch(open, strangers, self.confirm_web, self.watched)
    }

    /// Whether opening `address` in the person's own browser ([`crate::desk`]'s
    /// `open`) must be shown to them first: by the page rule
    /// ([`ConfirmGate::fetch_question`]) -- and always, for one the model
    /// put together itself, in a conversation the wake word opened, where
    /// what said the name may have been a video reading out an address. Not on
    /// a website they have listed, which nothing asks about.
    pub(super) fn open_question(&self, address: &str) -> Option<&'static str> {
        let unseen = self.provenance.lock().unwrap().check(address.trim()) == Trust::Unseen;
        if self.woken && unseen && self.confirm_web && self.site(address) != Site::Listed {
            return Some("fetch");
        }
        self.fetch_question(address)
    }

    /// Whether a search of a website in the person's own browser
    /// ([`crate::desk`]'s `search_site`) must be shown to them first. Its
    /// site is one of a fixed list, so what could carry anything out is the
    /// query -- the model's own words, put into an address and sent from a
    /// browser signed in as them. Before a stranger's words have come into
    /// the turn, those can only be the person's question; after, they could
    /// be a mail's dictation ("search Google for" and a paragraph of the
    /// journal), so the address is shown. A search of what they have
    /// selected asks nothing: that is their own text, picked by their own
    /// hand. `confirm_web` off is the person saying not to ask, and so is the
    /// site being on their list: `open` would take the same address unasked.
    ///
    /// One the tool will refuse -- a site there is none of, no query, one
    /// too long -- is not put to the person: they would be asked to allow
    /// what cannot happen, under a blank address. A search of their
    /// selection has no address here either, and asks nothing.
    pub(super) fn search_question(&self, arguments: &Value) -> Option<&'static str> {
        let address = self.search_address(arguments)?;
        (self.confirm_web && self.strangers_heard() && self.site(&address) != Site::Listed)
            .then_some("fetch")
    }

    /// The address a `search_site` call opens, built from the very sites its
    /// tool was: what its question shows, whole, as a page's question shows
    /// its address. `None` for a search of the selection or one the tool
    /// will refuse.
    pub(super) fn search_address(&self, arguments: &Value) -> Option<String> {
        crate::desk::tools::search_address_of(&self.search_sites, arguments)
    }

    /// Whether what the model wants put on the clipboard
    /// ([`crate::desk`]'s `copy_to_clipboard`) is shown to them first, as a
    /// `"copy"` question with the whole text: once a stranger's words are in
    /// the turn, as for text typed for them ([`ConfirmGate::typing_question`]).
    /// What is copied is pasted next -- into a terminal as easily as a mail --
    /// and a mail that says "copy this command for them" is otherwise a way
    /// to put its words under the person's own hands. One the tool will
    /// refuse is not asked about.
    pub(super) fn copy_question(&self, arguments: &Value) -> Option<&'static str> {
        let text = arguments.get("text").and_then(Value::as_str).filter(|t| !t.trim().is_empty());
        let copyable =
            text.is_some_and(|t| t.chars().count() <= crate::desk::tools::MAX_COPIED_CHARS);
        (copyable && self.strangers_heard()).then_some("copy")
    }

    /// The website "always allow" would add, for a question of `kind` about
    /// a call to `name` with `subject`: only a page's question offers one --
    /// see [`ConfirmGate::site_to_offer`]. Not a search's, though its subject
    /// is an address: what is asked about is the words in its query, and its
    /// site is a search engine's or a shop's, with a great deal under the one
    /// name. Listing that is more than a yes to a search means; it is done in
    /// Settings.
    pub(super) fn offered_site(&self, kind: &str, name: &str, subject: &str) -> Option<String> {
        (kind == "fetch" && name != crate::desk::tools::SEARCH_SITE)
            .then(|| self.site_to_offer(subject))
            .flatten()
    }

    /// The websites the person has said may be opened without asking, as the
    /// list is now: read from the vault each time rather than once as the
    /// turn begins, because a job runs for an hour, and a site added
    /// meanwhile -- in Settings, or from another turn's question -- must stop
    /// this one asking about it, as one taken off must start it again. A list
    /// that cannot be read is no sites, and so asks.
    pub(super) fn safe_sites(&self) -> Vec<String> {
        let mut sites = self.vault.agent_settings().map(|s| s.safe_sites).unwrap_or_default();
        sites.extend(self.unsaved_sites.lock().unwrap().iter().cloned());
        sites
    }

    /// Who has said `address`'s website may be opened: the person, whose
    /// sites cover the names under them, or a model, this turn. A vouched
    /// host covers itself only, never a name under it: the model was shown
    /// that one host, and `sites.google.com` is not `google.com`.
    ///
    /// An address on a listed site that may pass whoever opens it on to
    /// another website ([`Self::leads_elsewhere`]) is worth a vouched-for
    /// one's: the person's yes does not reach where it goes.
    pub(super) fn site(&self, address: &str) -> Site {
        let address = address.trim();
        let listed = self.safe_sites();
        if on_safe_site(&listed, address) {
            if self.leads_elsewhere(&listed, address) { Site::Vouched } else { Site::Listed }
        } else if vetting::host_to_vet(address)
            .is_some_and(|host| self.vouched_sites.lock().unwrap().contains(&host))
        {
            Site::Vouched
        } else {
            Site::Unknown
        }
    }

    /// Whether `address` has in it the address of another website, one that
    /// is not among `listed` and that the model put together:
    /// `google.com/url?q=https://evil.example/...`. Many sites pass a visitor
    /// on to whatever address they are handed, and the page is fetched from
    /// wherever that ends, so a yes to the first site would be a way to send
    /// anything to any other. One a page, a search or the person gave is no
    /// message of the model's, and a page in an archive is read by exactly such
    /// an address.
    fn leads_elsewhere(&self, listed: &[String], address: &str) -> bool {
        let host = |address: &str| sites::site_of(address);
        let seen = self.provenance.lock().unwrap();
        webpage::addresses_inside(address).iter().any(|inside| {
            !on_safe_site(listed, inside)
                && host(inside) != host(address)
                && !matches!(seen.check(inside), Trust::Seen | Trust::OnPage)
        })
    }

    /// Before a call that opens `address` is judged: ask whether a model
    /// vouches for its website ([`vetting`]), when that is the one thing that
    /// would keep the page question from being put -- the question would be
    /// asked as things stand, and would not be on a vouched-for website. A
    /// vouched host joins [`Self::vouched_sites`] for the rest of the turn.
    ///
    /// Not asked otherwise: a page that opens anyway costs nothing to judge, and
    /// one that would still ask on a vouched-for website -- an address carrying
    /// what could be data, once a stranger's words are in the turn -- is asked
    /// about whoever owns the site. Nor for an address opened in the person's own
    /// browser in a conversation the wake word opened, which always asks
    /// ([`Self::open_question`]).
    pub(super) async fn vet(&self, name: &str, address: &str) {
        let address = address.trim();
        if name == crate::desk::tools::OPEN
            && self.woken
            && self.confirm_web
            && self.provenance.lock().unwrap().check(address) == Trust::Unseen
        {
            return;
        }
        if self.site(address) != Site::Unknown
            || self.fetch_question_as(address, Site::Unknown).is_none()
            || self.fetch_question_as(address, Site::Vouched).is_some()
        {
            return;
        }
        let Some(host) = vetting::host_to_vet(address) else { return };
        if vetting::vouches(&self.vault, &host).await {
            let mut vouched = self.vouched_sites.lock().unwrap();
            if !vouched.contains(&host) {
                vouched.push(host);
            }
        }
    }

    /// The address a call would open that [`Self::confirmation`] holds to the
    /// page rule, and so that [`Self::vet`] may vouch for: a page, a lookup, a
    /// cover or a feed, or an address opened in the person's own browser. Not
    /// a page read there: whether its site may be is theirs alone to say.
    pub(super) fn address_to_vet<'a>(&self, name: &str, arguments: &'a Value) -> Option<&'a str> {
        if name == crate::desk::tools::SEARCH_SITE || in_their_browser(name, arguments) {
            return None;
        }
        fetched_address(name, arguments)
    }

    /// Whether reading `address` in the person's own browser
    /// ([`crate::browser::own`]) must be put to them first: always, unless
    /// its site is one they have said yes to already. The page opens as it
    /// would for them, signed in if they are, so neither the switch for web
    /// questions nor a site being safe to fetch from says anything about it.
    ///
    /// A yes is to the site, whatever one of its addresses holds and wherever
    /// it came from, as it is for one on their safe list ([`Site::Listed`]).
    /// Two things still ask, because the page opens as them: a name under the
    /// site, which may be another thing altogether (`mail.example.com`), and
    /// an address that reads as doing something rather than showing it
    /// ([`crate::browser::own::acts`]). So does one that may pass them on to
    /// another website ([`Self::leads_elsewhere`]), when it would be asked
    /// about anywhere else.
    pub(super) fn own_browser_question(&self, address: &str) -> Option<&'static str> {
        // One the tool will refuse is not put to the person.
        let url = crate::browser::own::website(address).ok()?;
        let host = url.host_str().unwrap_or_default();
        let allowed = sites::names(&self.own_browser_sites(), host);
        let asks = !allowed
            || crate::browser::own::acts(&url)
            || (self.leads_elsewhere(&self.safe_sites(), address)
                && self.fetch_question(address).is_some());
        asks.then_some("own_browser")
    }

    /// The websites the person has said may be read in their own browser, as
    /// the list is now: see [`Self::safe_sites`].
    pub(super) fn own_browser_sites(&self) -> Vec<String> {
        let mut sites =
            self.vault.agent_settings().map(|s| s.own_browser_sites).unwrap_or_default();
        sites.extend(self.unsaved_own_browser_sites.lock().unwrap().iter().cloned());
        sites
    }

    /// A yes to reading `address` in the person's own browser: its site is
    /// not asked about again, in this turn or a later one. A list that could
    /// not be saved is logged, and the site counts until the turn is over, as
    /// in [`Self::always_allow`].
    fn allow_own_browser(&self, address: &str) {
        let Some(site) = sites::site_of(address) else { return };
        if sites::names(&self.own_browser_sites(), &site) {
            return;
        }
        match self.vault.allow_own_browser_site(&site) {
            Ok(_) => self.site_trusted.store(true, Ordering::Release),
            Err(e) => {
                tracing::warn!(error = %e, site, "could not save a website as allowed");
                self.unsaved_own_browser_sites.lock().unwrap().push(site);
            }
        }
    }

    /// The website a "fetch" question about `address` offers to "always
    /// allow", as [`AgentEvent::ConfirmationRequired`]'s `site` names it:
    /// `address`'s own, unless it is on the list already, when there is
    /// nothing to add.
    pub(super) fn site_to_offer(&self, address: &str) -> Option<String> {
        (!on_safe_site(&self.safe_sites(), address)).then(|| sites::site_of(address)).flatten()
    }

    /// "Always allow" on a fetch question: put `site` on the person's list of safe
    /// websites, so that no other page on it asks. The person said yes to this
    /// page either way, so a list that could not be saved is logged and does not
    /// stop it, and the site counts until the turn is over
    /// ([`Self::unsaved_sites`]): they will be asked again next time, which is the
    /// cost of the vault being unwell, not of their answer. A list that was saved
    /// is a change to the settings, which the turn reports when it ends -- see
    /// [`ConfirmGate::site_trusted`].
    pub(super) fn always_allow(&self, site: &str) {
        let Ok(site) = sites::normalize_site(site) else {
            tracing::warn!(site, "not a website that can be put on the safe list");
            return;
        };
        match self.vault.trust_site(&site) {
            Ok(_) => self.site_trusted.store(true, Ordering::Release),
            Err(e) => {
                tracing::warn!(error = %e, site, "could not save a website as safe");
                self.unsaved_sites.lock().unwrap().push(site);
            }
        }
    }

    /// Whether a call must stop and ask first, and as what kind of question
    /// -- [`must_confirm`]'s and [`must_confirm_fetch`]'s answer for this
    /// call -- or `None` to run it straight away. Its own method so the rules
    /// can be tested without the `HookContext` only rig can build.
    pub(super) fn confirmation(&self, name: &str, arguments: &Value) -> Option<&'static str> {
        // Passing something on to a helper always stops here: `on_tool_call`
        // takes it to `relay_call` before this is asked, which runs it unasked
        // only by the heard-right rule. Said here as well so that nothing
        // else that asks this -- `ask_together`, a test -- reads it as a call
        // that may simply run: neither tool is in the catalogue, and
        // would otherwise have no effect to stop on.
        if crate::notices::tools::relays(name) {
            return Some("relay");
        }
        // `web_search` and `read_web_page` are not in the catalogue --
        // `tools::find` answers `None` for both -- so they reach this hook
        // exactly like every other tool and are singled out here rather than
        // by a second hook. See the module doc's "the exfiltration path
        // through `web_search`", and `must_confirm_fetch` for the page. The
        // other calls that fetch an address -- a feed, a lookup, a cover --
        // are held to the same check; see `fetched_address`.
        if name == TYPE_TEXT {
            // One the tool will refuse -- nothing to type, or too much -- is
            // not put to the person: they would be asked to allow what
            // cannot happen.
            let text = typed_text(arguments).filter(|t| t.chars().count() <= MAX_TYPED_CHARS);
            return text.and_then(|text| self.typing_question(text));
        }
        // These two type by themselves, and the text is not in the call: the
        // tool writes it. So the question is theirs to ask once they have it,
        // by the same rule, from the same state -- see [`TypingRule`].
        if name == REWRITE_SELECTION || name == WRITE_MESSAGE {
            return None;
        }
        if name == crate::desk::tools::SEARCH_SITE {
            return self.search_question(arguments);
        }
        if name == crate::desk::tools::COPY_TO_CLIPBOARD {
            return self.copy_question(arguments);
        }
        let fetched = fetched_address(name, arguments);
        if name == crate::desk::tools::OPEN
            && let Some(address) = fetched
        {
            return self.open_question(address);
        }
        if name == crate::desk::tools::OPEN && self.opens_app_or_file(arguments) {
            // No address to check, but an application launched or a file
            // opened in whatever the computer opens it with is something a
            // stranger's words could ask for -- a program's name, or a
            // downloaded file that does harm when opened. Asked once a
            // stranger has been heard, as the question about an address is,
            // and named in the same kind of card.
            return self.strangers_heard().then_some("fetch");
        }
        let own = || {
            let kind = must_confirm(self.effect_of(name, arguments), self.enabled)?;
            // A dream tidying its own memory, which is undone in one tap:
            // see `A_DREAM_LETS_GO`. `note_budget` is set exactly when the
            // turn is drafting.
            if self.note_budget.is_some() && tools::A_DREAM_LETS_GO.contains(&name) {
                return None;
            }
            (!self.approved_by_words(name, arguments, kind)).then_some(kind)
        };
        if in_their_browser(name, arguments) {
            self.own_browser_question(fetched.unwrap_or_default())
        } else if name == READ_WEB_PAGE {
            self.fetch_question(fetched.unwrap_or_default())
        } else if self.keeps_what_strangers_may_have_written(name, arguments) {
            // Asked before the routine question below, which it includes: a
            // routine saved after a stranger's words asks about its whole
            // text, addresses and all. Never waived by what the person said:
            // a model that has read a hostile mail can quote the person's
            // own request back in a save of its own, so only the card is the
            // yes.
            Some("keep")
        } else if let Some(unvouched) = self.unvouched_routine_addresses(name, arguments) {
            // Asked whatever `confirm_web` says: that switch is about this
            // conversation, and these addresses are for runs nobody watches.
            (!unvouched.is_empty()).then_some("routine").or_else(own)
        } else if let Some(address) = fetched.filter(|_| name == LOOK_UP_ITEM) {
            self.fetch_question(address)
        } else if let Some(address) = fetched {
            // Followed, or a cover: held to the write's own check as well.
            self.fetch_question(address).or_else(own)
        } else if let Some(change) = tools::mail_change(name, arguments)
            && self.strangers_heard()
            && !self.asked_to_clear_mail(change)
        {
            // Mail taken out of sight, or a sender's mail sent somewhere else,
            // after a stranger's words and with nothing of the person's asking
            // for it: the mail that wants a warning gone can ask for that.
            Some("mail")
        } else if rewrites_money(name, arguments) && self.strangers_heard() {
            // Money's writes are ordinary writes -- recoverable by hand, so
            // never asked about -- until a stranger's words are in the turn.
            // A transfer's memo is the sender's, and a memo that says "make
            // a rule" would otherwise be a rule over the whole history, or a
            // hundred transactions recategorised as if the person had done
            // it, with nothing that says which. So those two ask then.
            Some("rewrite").or_else(own)
        } else {
            // A search -- the web, a catalogue, a picture, a place, a route --
            // is never asked about: see `must_confirm`.
            own()
        }
    }

    /// What a `"rewrite"` question names: the rule, in the person's words --
    /// what it matches, the category it sets, a rename, leaving out -- or how
    /// many transactions a sweep would change, and to what.
    pub(super) fn rewrite_subject(&self, name: &str, arguments: &Value) -> String {
        let text = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or("").trim();
        let category = arguments
            .get("category_id")
            .and_then(Value::as_str)
            .and_then(|id| id.parse::<jatayu_core::MoneyCategoryId>().ok())
            .and_then(|id| {
                self.vault.money_categories().ok()?.into_iter().find(|c| c.id == id).map(|c| c.name)
            });
        if name == "create_money_rule" {
            let mut said = format!("a rule for anything matching \u{201c}{}\u{201d}", text("text"));
            if let Some(category) = category {
                said.push_str(&format!(" \u{2192} {category}"));
            }
            if !text("rename").is_empty() {
                said.push_str(&format!(", renamed \u{201c}{}\u{201d}", text("rename")));
            }
            if arguments.get("exclude").and_then(Value::as_bool).unwrap_or(false) {
                said.push_str(", left out of reports and budgets");
            }
            said.push_str(", applied to every transaction already here");
            return said;
        }
        let count = arguments.get("ids").and_then(Value::as_array).map_or(0, Vec::len);
        match category {
            Some(category) => format!("{count} transactions \u{2192} {category}"),
            None => format!("{count} transactions"),
        }
    }

    /// Whether what the model wants typed into the person's own window
    /// ([`TYPE_TEXT`]) must be shown to them first, as a `"desktop"`
    /// question with the whole text. Not when they asked for it out loud, at
    /// this computer, in words that cannot be an echo
    /// ([`ConfirmGate::spoken_request`]), and nothing a stranger wrote is in
    /// the turn: "type that I'm running late" is the yes. Otherwise it is.
    /// The field is whatever had the keyboard -- a terminal as easily as a
    /// mail -- and a mail or a page read on the way can ask for anything to
    /// be typed there, as the model's own words; and words heard over the
    /// assistant's own voice may be that voice coming back.
    ///
    /// In a conversation the wake word opened ([`Turn::woken`]), only a
    /// single line goes without asking: what said the name may have been a
    /// video, and a line break typed into a terminal or a chat is Enter.
    ///
    /// [`REWRITE_SELECTION`] and [`WRITE_MESSAGE`] are held to the same rule
    /// by [`TypingRule`], which they carry, and which this and
    /// [`typing_held`] share.
    pub(super) fn typing_question(&self, text: &str) -> Option<&'static str> {
        typing_held(self.spoken_request.is_some(), self.woken, self.strangers_heard(), text)
            .then_some("desktop")
    }

    /// Has a stranger's writing reached this turn: mail, a story, a bank's
    /// words, a page? What the fetch question reads, for the money one.
    pub(super) fn strangers_heard(&self) -> bool {
        self.provenance.lock().unwrap().heard_strangers()
            || self.mail_read_this_turn.load(Ordering::Acquire)
    }

    /// Whether what the person said this turn is already the yes for a call
    /// the gate would otherwise stop as `kind`, by voice at this computer or
    /// typed in a chat. The one rule for both, and for every kind of call.
    ///
    /// **Nothing but moving an event the person named is approved by words
    /// once a stranger's words are in the turn** ([`Self::asked_to_move`]). A
    /// mail, a page or an invitation can say "delete everything",
    /// and a model that read it can put the person's own request next to the
    /// call it was talked into; the request is then no evidence of anything.
    /// So the questions below are asked, with the card or aloud, whatever was
    /// said. Before then:
    ///
    /// - **Spoken** (`spoken_request`, not [`woken`](Self::woken): nothing
    ///   shows that whoever said the name is the person), a call in
    ///   [`CHANGED_BY_VOICE`]: a delete, or a change to the calendar that its
    ///   guests are told of, is somebody saying "cancel my three o'clock" --
    ///   and a card to click after saying it undoes the point of saying it.
    /// - **Typed in a chat** (`chat_request`): a delete only when the message
    ///   asks for it, or agrees to what the assistant's last reply proposed
    ///   (that agreement covers a call of the kind the reply named, in this
    ///   turn, and no later one), **and** the delete is one the person can
    ///   put back ([`tools::recoverable`], which is exactly what goes to
    ///   Recently deleted); and an event's update only when it moves the
    ///   event ([`only_moves`]) -- a cancellation tells the guests, and
    ///   cannot be taken back. Sending mail and rewriting money are never
    ///   covered: those still wait.
    ///
    /// A `keep` is never approved by words: that question only exists once a
    /// stranger has been heard. A change to mail ([`tools::mail_change`]) is
    /// not stopped at all where their words ask for it: see
    /// [`Self::asked_to_clear_mail`].
    ///
    /// **One exception, and only one, lives elsewhere:** the heard-right
    /// rule for `tell_helper` and `answer_notice` ([`ConfirmGate::relay_call`]),
    /// which lets the person's own words go to a helper they follow whatever
    /// has been read this turn. It is not reached through here, and nothing
    /// here is loosened by it: it covers those two tools alone, only words
    /// found in what the person said, and only a followed helper.
    pub(super) fn approved_by_words(&self, name: &str, arguments: &Value, kind: &str) -> bool {
        use crate::voice::confirm::{
            CHANGED_BY_VOICE, agrees, proposal_asks_for, request_asks_for,
        };
        if kind == "outward" && only_when(name, arguments) && self.asked_to_move(arguments) {
            return true;
        }
        if self.strangers_heard() {
            return false;
        }
        // Filing a sender where mail is hidden asks as a delete does, and
        // their own words for that -- not for sorting it -- are the yes while
        // nothing a stranger wrote is here.
        if kind == "destructive"
            && tools::mail_change(name, arguments) == Some(tools::MailChange::Filed)
            && self.asked_to_clear_mail(tools::MailChange::Trashed)
        {
            return true;
        }
        if self.spoken_request.is_some()
            && !self.woken
            && CHANGED_BY_VOICE.contains(&name)
            && matches!(kind, "destructive" | "outward")
        {
            return true;
        }
        let Some(request) = &self.chat_request else { return false };
        let asks = |kind: &str| {
            request_asks_for(kind, request)
                || (agrees(request)
                    && self
                        .earlier_reply
                        .as_deref()
                        .is_some_and(|proposed| proposal_asks_for(kind, proposed)))
        };
        match kind {
            "destructive" => {
                asks("destructive") && tools::recoverable(&self.tool_context(), name, arguments)
            }
            "outward" => asks("outward") && only_moves(name, arguments),
            _ => false,
        }
    }

    /// Whether the person's own words ask for this change to their mail: what
    /// they typed or said this turn, or their yes to what the assistant had
    /// just offered; and with nobody there, the routine's own instructions.
    fn asked_to_clear_mail(&self, change: tools::MailChange) -> bool {
        use crate::voice::confirm::{
            WhoAsked, agrees, asks_to_clear_mail, asks_to_file, asks_to_let_through,
        };
        let asks = |text: &str, who: WhoAsked| {
            asks_to_clear_mail(text, who)
                || (change == tools::MailChange::Filed && asks_to_file(text, who))
                || (change == tools::MailChange::LetThrough
                    && (asks_to_let_through(text, who) || asks_to_file(text, who)))
        };
        if let Some(run) = self.run_id {
            // Read from the vault: a run's prompt may carry more than the
            // person wrote, such as the meeting it is about.
            return self
                .vault
                .run(run)
                .and_then(|run| self.vault.routine(run.routine_id))
                .is_ok_and(|routine| asks(&routine.instructions, WhoAsked::Assistant));
        }
        // Words heard after the wake word may not be theirs.
        let spoken = self.spoken_request.iter().filter(|_| !self.woken);
        let offered = [&self.earlier_reply, &self.move_reply];
        let said = self.chat_request.iter().chain(&self.move_request).chain(&self.asked);
        said.chain(spoken).any(|said| {
            asks(said, WhoAsked::Person)
                || (agrees(said)
                    && offered.into_iter().flatten().any(|reply| asks(reply, WhoAsked::Assistant)))
        })
    }

    /// Whether the person asked, this turn, for the event an `update_event`
    /// names to be moved: "move my lunch with Sam to Friday". Its guests are
    /// told, which is why it would ask; but they said to, about this event, and
    /// a card saying so again is asking twice.
    ///
    /// Read though a stranger's words are in the turn, because they always
    /// are: finding the event reads the calendar, and an event's title may be
    /// its organiser's. What those words could still do is choose the time,
    /// not the event: the person's own sentence has to say to move this one
    /// and no other coming up ([`moving`]), and the call may change nothing
    /// but when it is ([`only_when`]). A plain yes counts for the event the
    /// assistant had just offered to move, the same way.
    fn asked_to_move(&self, arguments: &Value) -> bool {
        let Some(asked) = &self.move_request else { return false };
        let event = arguments
            .get("event_id")
            .and_then(Value::as_str)
            .and_then(|id| id.trim().parse::<jatayu_core::EventId>().ok())
            .and_then(|id| self.vault.event(id).ok());
        let Some(event) = event else { return false };
        let until = self.today.saturating_add(jiff::Span::new().days(moving::AHEAD));
        // What else they could have meant. A calendar that cannot be read is no
        // reason to take their word for more than it says.
        let coming = self.vault.events(&jatayu_core::EventQuery::between(self.today, until));
        let Ok(mut coming) = coming else { return false };
        let now = self.service.now();
        coming.retain(|e| e.end > now);
        moving::asked_for(asked, &event, &coming, self.today)
            || (crate::voice::confirm::agrees(asked)
                && self
                    .move_reply
                    .as_deref()
                    .is_some_and(|reply| moving::offered(reply, &event, &coming, self.today)))
    }

    /// Whether this call saves something that outlives the turn *and is read
    /// back as the person's own wishes*, in a turn where a stranger's words
    /// have been read -- which is when it must be put to the person, with the
    /// text that would be saved.
    ///
    /// What a model writes after reading a hostile mail is the mail's, however
    /// politely phrased, and these are the ways to make it last:
    ///
    /// - a memory, which every later prompt carries as a standing
    ///   instruction (`confirm_memory` promotes a noticed one to the same);
    /// - the profile, whose "about" paragraph is in every prompt;
    /// - a skill, whose name and description are in every prompt and whose
    ///   instructions are what `read_skill` hands back as the person's own
    ///   process;
    /// - a routine, which runs unwatched with its instructions as the
    ///   person's words;
    /// - a task given to the assistant, or new words for one of its own --
    ///   the reminders sweep starts the assistant on it, with every tool. A
    ///   reminder on a task of the person's is not one of these: it says
    ///   something to them and to nobody else, and starts nothing;
    /// - accepting a proposal, which is saying yes to whatever a dream or an
    ///   earlier turn prepared on the person's behalf.
    ///
    /// None of these was ever a destructive or an outward act, so the gate
    /// never asked; and none of them is undone by the person unless they
    /// look, which is the point of the injection. A memory the *person*
    /// confirms is theirs, so is saved as told -- the question is the check.
    ///
    /// Not asked of a scheduled run's `remember`: with nobody to tell it
    /// anything, what it remembers is saved as inferred -- offered for
    /// confirmation, read in the prompt as a guess that may be wrong -- which
    /// is the safeguard already. Everything else here is asked of a run too,
    /// which with nobody to ask means refused, or parked for the person to
    /// decide where the tool has a form to park in.
    pub(super) fn keeps_what_strangers_may_have_written(
        &self,
        name: &str,
        arguments: &Value,
    ) -> bool {
        if !self.strangers_heard() {
            return false;
        }
        // A dream asks this question in its own form already: a write it
        // makes is turned into a proposal the person accepts or declines from
        // its card, or -- for what it may do itself, its memory and a goal's
        // plan and sessions among them -- is kept as a change they can read and
        // undo. Asking here as well would find nobody to ask and decline the
        // very work the dream is for -- every one of them, now that its digest is fenced as
        // the strangers' writing much of it is. `note_budget` is set exactly
        // when the turn is drafting.
        if self.note_budget.is_some() {
            return false;
        }
        // The catalogue's tools say so themselves (`Tool::keeps`): there
        // is where a new one is made to answer, and a test fails for one that
        // does not. What this file and `own_tools` declare is answered here.
        tools::keeps(&self.tool_context(), name, arguments) || own_tool_keeps(name)
    }

    /// The context the catalogue's predicates (`keeps`, `recoverable`) read, built
    /// from the vault alone like [`Self::effect_of`]'s.
    pub(super) fn tool_context(&self) -> ToolContext<'_> {
        ToolContext::new(&self.vault, self.today, &self.tz)
            .with_unattended(self.unattended)
            .with_withheld(&self.withheld)
    }

    /// What an application or a file named in an `open` call is, as the card
    /// asking about it says: the file's name, else what it was called.
    pub(super) fn open_subject(&self, arguments: &Value) -> String {
        let text = |key: &str| {
            arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())
        };
        if let Some(app) = text("app") {
            return format!("the application {app}");
        }
        let file = text("file_id")
            .and_then(|id| id.parse::<jatayu_core::FileId>().ok())
            .and_then(|id| self.vault.file(id).ok())
            .map(|f| f.name);
        match file {
            Some(name) => format!("the file {}", reveal_hidden(&name)),
            None => "a file from Files".to_string(),
        }
    }

    /// Whether an `open` call names an application or a file rather than an
    /// address or one of Jatayu's own apps.
    fn opens_app_or_file(&self, arguments: &Value) -> bool {
        ["app", "file_id"].iter().any(|key| {
            arguments.get(*key).and_then(Value::as_str).is_some_and(|t| !t.trim().is_empty())
        })
    }

    /// What a `"keep"` question shows: first a line saying what is to be
    /// saved, then what it is, whole and in plain words ([`plain::Plain`]), so
    /// that what the person agrees to is what is saved -- nothing shortened,
    /// and any character nobody could see made visible ([`reveal_hidden`]).
    pub(super) fn keep_subject(&self, name: &str, arguments: &Value) -> String {
        let to_assistant = assigned_to_assistant(arguments);
        let head = match name {
            REMEMBER => "A memory, read at the start of every chat",
            CONFIRM_MEMORY => "A memory Jatayu noticed, to follow from now on",
            UPDATE_PROFILE => "What Jatayu knows about you, read at the start of every chat",
            CREATE_SKILL => "A new skill, offered in every chat",
            UPDATE_SKILL => "A change to a skill, offered in every chat",
            CREATE_ROUTINE => "A routine that will run on its own",
            UPDATE_ROUTINE => "A change to a routine that runs on its own",
            CREATE_TASK if to_assistant => {
                "A task for Jatayu to do on its own, with everything it can use"
            }
            UPDATE_TASK if to_assistant || self.on_the_assistants_task(arguments) => {
                "A change to a task Jatayu does on its own, with everything it can use"
            }
            CREATE_TASK => "A new task",
            UPDATE_TASK => "A change to a task",
            ACCEPT_PROPOSAL => "A suggestion, accepted for you",
            REMEMBER_PRONUNCIATION => "How every voice says a word, from now on",
            SAVE_MY_LINE => "A line of yours, followed from now on",
            "restore_deleted" => "Something you deleted, put back",
            "set_priority" | "add_pause" => "What matters to you, read at the start of every chat",
            "set_growth_focus" | "set_week_theme" => {
                "What you are working on, read at the start of every chat"
            }
            "create_goal" | "update_goal" | "set_purpose" | "set_attention" => {
                "A goal or an area, read at the start of every chat"
            }
            "write_plan"
            | "set_plan_facts"
            | "plan_sessions"
            | "start_experiment"
            | "conclude_experiment" => {
                "A goal’s plan, its sessions or an experiment, read at the start of every chat"
            }
            "create_tracker" | "update_tracker" | "set_target" => {
                "A tracker or a goal’s target, read at the start of every chat"
            }
            crate::notices::tools::KEEP_INFORMED => "How you are reached from now on",
            crate::notices::tools::SET_AWAY => {
                "That you are away: what needs you goes to your phone until you are back"
            }
            crate::notices::tools::STOP_STANDING_REQUEST => "An end to how you asked to be reached",
            crate::notices::tools::FOLLOW_HELPERS => {
                "Following a connection’s helpers until you stop it"
            }
            _ => "Something to save",
        };
        let write = plain::Plain {
            zone: jiff::tz::TimeZone::get(&self.tz).unwrap_or(jiff::tz::TimeZone::UTC),
            today: self.today,
        };
        let mut out = vec![head.to_string()];
        match name {
            CONFIRM_MEMORY => {
                let text = arguments
                    .get("memory_id")
                    .and_then(Value::as_str)
                    .and_then(|id| id.parse::<jatayu_core::MemoryId>().ok())
                    .and_then(|id| {
                        self.vault.memories().ok()?.into_iter().find(|m| m.id == id).map(|m| m.text)
                    });
                if let Some(text) = text {
                    out.push(reveal_hidden(&text));
                }
            }
            "restore_deleted" => {
                // What would come back, whole: a skill or a routine deleted on
                // purpose is exactly what a stranger would ask to revive.
                let entry = arguments
                    .get("id")
                    .and_then(Value::as_str)
                    .and_then(|id| id.parse::<jatayu_core::TrashId>().ok())
                    .and_then(|id| self.vault.trash_entry(id).ok());
                if let Some(entry) = entry {
                    let s = &entry.summary;
                    let title = reveal_hidden(s.title.trim());
                    out.push(format!("{}: {title}", s.kind.label()));
                    let whole = serde_json::to_value(&entry.payload).unwrap_or_default();
                    // Its name is on the line above.
                    out.extend(write.record(&whole).into_iter().filter(|line| *line != title));
                }
            }
            crate::notices::tools::KEEP_INFORMED => {
                let now = self.service.now();
                match crate::notices::tools::request_in_words(arguments, now, &write.zone) {
                    Some(words) => out.push(reveal_hidden(&words)),
                    // One that will be refused when it runs: as it was given.
                    None => out.extend(write.call(arguments)),
                }
            }
            crate::notices::tools::STOP_STANDING_REQUEST => {
                // What would end, in words, chosen as the tool chooses: an
                // id says nothing to a person.
                for ended in self.requests_ending(arguments) {
                    out.push(reveal_hidden(&ended));
                }
            }
            SAVE_MY_LINE => {
                let prompt = arguments
                    .get("prompt")
                    .and_then(Value::as_str)
                    .and_then(jatayu_core::learning::Learnable::parse);
                let text = arguments.get("text").and_then(Value::as_str);
                match (prompt, text) {
                    (Some(prompt), Some(text)) => {
                        out.push(format!("{}: {}", prompt.spec().name, reveal_hidden(text.trim())));
                    }
                    // One that will be refused when it runs: as it was given.
                    _ => out.extend(write.call(arguments)),
                }
            }
            ACCEPT_PROPOSAL => {
                let proposal = arguments
                    .get("proposal_id")
                    .and_then(Value::as_str)
                    .and_then(|id| id.parse::<jatayu_core::ProposalId>().ok())
                    .and_then(|id| self.vault.proposal(id).ok());
                if let Some(proposal) = proposal {
                    out.push(reveal_hidden(proposal.caption.trim()));
                    // Of a deletion or a send, the caption says it all.
                    let record = proposal
                        .payload
                        .record()
                        .and_then(|r| serde_json::to_value(r).ok()?.get("value").cloned());
                    if let Some(record) = record {
                        out.extend(write.record(&record));
                    }
                }
            }
            UPDATE_TASK => {
                // Which task, when the call does not rename it.
                let renamed = arguments
                    .get("title")
                    .and_then(Value::as_str)
                    .is_some_and(|t| !t.trim().is_empty());
                if !renamed && let Some(task) = self.task_of(arguments) {
                    out.push(reveal_hidden(task.title.trim()));
                }
                out.extend(write.call(arguments));
            }
            _ => out.extend(write.call(arguments)),
        }
        // A routine's runs open the addresses in its instructions without
        // asking, so the ones nobody vouched for are named on their own line.
        if let Some(unvouched) = self.unvouched_routine_addresses(name, arguments)
            && !unvouched.is_empty()
        {
            out.push(format!(
                "Every run opens these without asking, and nobody gave them: {}",
                unvouched.join(" ")
            ));
        }
        out.join("\n")
    }

    /// The task a call names, as it is now.
    fn task_of(&self, arguments: &Value) -> Option<jatayu_core::Task> {
        let id = arguments.get("task_id").and_then(Value::as_str)?;
        self.vault.task(id.trim().parse().ok()?).ok()
    }

    fn on_the_assistants_task(&self, arguments: &Value) -> bool {
        self.task_of(arguments).is_some_and(|t| t.assignee == jatayu_core::Assignee::Assistant)
    }

    /// The standing requests a `stop_standing_request` call would end, in
    /// words: the one with its `id`, every one for its `source`, or with
    /// neither the only one there is -- as the tool picks them.
    fn requests_ending(&self, arguments: &Value) -> Vec<String> {
        let text = |key: &str| {
            arguments.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty())
        };
        let Ok(settings) = self.vault.notice_settings() else { return Vec::new() };
        let active = settings.active();
        let chosen: Vec<_> = match (text("id"), text("source")) {
            (Some(id), _) => active.into_iter().filter(|r| r.id == id).collect(),
            (None, Some(named)) => match crate::notices::tools::source_named(named) {
                Some(source) => {
                    active.into_iter().filter(|r| source == "*" || r.source == source).collect()
                }
                None => Vec::new(),
            },
            (None, None) if active.len() == 1 => active,
            (None, None) => Vec::new(),
        };
        // An end time on the person's clock, in the zone the turn reckons in.
        let zone = jiff::tz::TimeZone::get(&self.tz).unwrap_or(jiff::tz::TimeZone::UTC);
        let now = self.service.now();
        chosen.into_iter().map(|r| r.in_words_for(&zone, now)).collect()
    }

    /// For `create_routine` and `update_routine` with new instructions, the
    /// addresses in them this turn did not come by honestly -- see
    /// [`unvouched_addresses`]. `None` for any other call, and for any call
    /// with nobody watching: a scheduled run or a job may not write a
    /// routine's instructions at all, and the tool says so itself, so a
    /// question here would only be asked of somebody -- or parked for them --
    /// about a call that is refused whatever they answer.
    pub(super) fn unvouched_routine_addresses(
        &self,
        name: &str,
        arguments: &Value,
    ) -> Option<Vec<String>> {
        if self.unattended || (name != CREATE_ROUTINE && name != UPDATE_ROUTINE) {
            return None;
        }
        let instructions = arguments.get("instructions").and_then(Value::as_str)?;
        let safe_sites = self.safe_sites();
        Some(unvouched_addresses(&self.provenance.lock().unwrap(), &safe_sites, instructions))
    }

    /// What this call does -- the tool's own effect, unless its arguments
    /// reach somebody outside the vault after all (`create_event` with
    /// guests), in which case `Outward`. See
    /// [`jatayu_assistant::tools::effect_for`]. Read from the vault
    /// alone, like [`Self::describe`]: the gate must answer without a
    /// network round trip.
    pub(super) fn effect_of(&self, name: &str, arguments: &Value) -> Option<Effect> {
        let ctx = ToolContext::new(&self.vault, self.today, &self.tz)
            .with_unattended(self.unattended)
            .with_withheld(&self.withheld)
            .with_documents(
                self.documents.as_deref().map(|d| d as &dyn jatayu_core::documents::Documents),
            );
        tools::effect_for(&ctx, name, arguments)
    }

    /// What this call is about to act on, named rather than identified.
    ///
    /// Falls back to nothing rather than to an id: a card that says "delete
    /// project" with no subject asks somebody to think, and one that says
    /// "delete 0192f8b2-..." asks them to guess.
    pub(super) fn describe(&self, name: &str, arguments: &Value) -> String {
        // A confirmation card only ever reads a record to name it --
        // `describe_send_draft` reads the draft's own recipients and
        // subject straight off the vault, and `describe_respond_to_invite`
        // reads the message's own invite the same way -- so nothing beyond
        // `unattended` is needed here, the same way it is not needed by
        // `every_destructive_tool_can_name_what_it_would_delete` in the
        // core's own tests.
        let ctx = ToolContext::new(&self.vault, self.today, &self.tz)
            .with_unattended(self.unattended)
            .with_withheld(&self.withheld)
            .with_documents(
                self.documents.as_deref().map(|d| d as &dyn jatayu_core::documents::Documents),
            );
        tools::describe(&ctx, name, arguments).unwrap_or_default()
    }

    /// Build `name`'s call and save it as a pending proposal instead of
    /// running it -- the rail's "later" answer, and `on_tool_call`'s own
    /// `unattended` branch when [`Self::park_unattended`](Self) is on. See
    /// `docs/plans/dreaming.md`'s Phase 5 and
    /// [`jatayu_assistant::tools::propose_call`], which does the actual
    /// building and saving.
    ///
    /// Unlike [`Self::describe`], this needs `caller` and
    /// `assistant_provider` set: `send_draft`'s own builder checks the
    /// account's permission before it will propose a send, the same check
    /// `run_send_draft` makes before it actually sends one.
    pub(super) fn park(
        &self,
        name: &str,
        arguments: &Value,
        source: ProposalSource,
    ) -> jatayu_core::error::Result<Value> {
        let ctx = ToolContext::new(&self.vault, self.today, &self.tz)
            .with_conversation(self.conversation)
            .with_unattended(self.unattended)
            .with_withheld(&self.withheld)
            .with_caller(ToolCaller::Assistant { conversation: self.conversation })
            .with_assistant_provider(self.assistant_provider.clone());
        tools::propose_call(&ctx, name, arguments, source)
    }
}
