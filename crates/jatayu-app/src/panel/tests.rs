use super::*;

fn card(id: &str) -> Panel {
    Panel::new(id, Owner::Meeting, Kind::Meeting, "Meeting", "Design sync")
}

#[test]
fn the_primary_button_is_drawn_rightmost() {
    let listed = [
        Action::new("take", "Take notes").primary(),
        Action::new("notNow", "Not now"),
        Action::new("open", "Open"),
    ];
    let ids: Vec<&str> = drawn_order(&listed).iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["notNow", "open", "take"]);
    let none = [Action::new("end", "End"), Action::new("mute", "Mute")];
    let ids: Vec<&str> = drawn_order(&none).iter().map(|a| a.id.as_str()).collect();
    assert_eq!(ids, ["end", "mute"], "without a primary the order is the card's own");
}

#[test]
fn a_card_reads_back_as_the_page_expects() {
    let mut panel = card("event:1:abc");
    panel.actions.push(Action::new("take", "Take notes").primary().icon("join"));
    let json = serde_json::to_value(&panel).unwrap();
    assert_eq!(json["owner"], "meeting");
    assert_eq!(json["kind"], "meeting");
    assert_eq!(json["tone"], "neutral");
    assert_eq!(json["actions"][0]["primary"], true);
    assert_eq!(json["actions"][0]["icon"], "join");
    assert!(json.get("count").is_none(), "absent, not null");
    assert!(json.get("blocks").is_none(), "an empty list is absent");
    assert!(json.get("expires").is_none());
    assert!(json["actions"][0].get("copy").is_none());
    let back: Panel = serde_json::from_value(json).unwrap();
    assert_eq!(back, panel);
}

#[test]
fn a_card_the_page_sends_back_without_the_optional_parts_still_reads() {
    let panel: Panel = serde_json::from_value(serde_json::json!({
        "id": "talk",
        "owner": "talk",
        "kicker": "Assistant",
        "title": "Listening",
    }))
    .unwrap();
    assert_eq!(panel.tone, Tone::Neutral);
    assert_eq!(panel.kind, Kind::Notice);
    assert!(panel.blocks.is_empty() && panel.actions.is_empty());
    assert!(!panel.meter && !panel.busy);
    assert!(panel.count.is_none() && panel.body.is_none() && panel.expires.is_none());
    assert_eq!(panel.owner, Owner::Talk);
}

#[test]
fn owners_kinds_and_tones_use_the_names_the_page_does() {
    let names = |value: serde_json::Value| value.as_str().unwrap().to_string();
    let owners = [
        Owner::Meeting,
        Owner::VoiceTyping,
        Owner::Talk,
        Owner::Mail,
        Owner::Notes,
        Owner::Recording,
        Owner::Ask,
    ]
    .map(|o| names(serde_json::to_value(o).unwrap()));
    assert_eq!(owners, ["meeting", "voiceTyping", "talk", "mail", "notes", "recording", "ask"]);
    let kinds = [Kind::Notice, Kind::Invite, Kind::VoiceTyping, Kind::Assistant]
        .map(|k| names(serde_json::to_value(k).unwrap()));
    assert_eq!(kinds, ["notice", "invite", "voiceTyping", "assistant"]);
    assert_eq!(serde_json::to_value(Tone::Attention).unwrap(), "attention");
    assert_eq!(serde_json::to_value(Rsvp::NeedsAction).unwrap(), "needsAction");
    assert_eq!(serde_json::to_value(ToolIcon::Calendar).unwrap(), "calendar");
    assert_eq!(serde_json::to_value(Decision::Rejected).unwrap(), "rejected");
}

#[test]
fn an_event_block_is_tagged_and_its_fields_are_beside_the_tag() {
    let block = Block::Event(EventCard {
        title: "Design sync".into(),
        when: "10:00–10:30".into(),
        date: Some("Today".into()),
        place: None,
        join: Some("Zoom".into()),
        calendar: None,
        people: vec![Person {
            name: "Ana".into(),
            email: Some("ana@example.com".into()),
            detail: None,
            status: Some(Rsvp::Tentative),
            organizer: true,
            you: false,
        }],
        rsvp: Some(Rsvp::NeedsAction),
    });
    let json = serde_json::to_value(&block).unwrap();
    assert_eq!(json["type"], "event");
    assert_eq!(json["title"], "Design sync");
    assert_eq!(json["join"], "Zoom");
    assert_eq!(json["rsvp"], "needsAction");
    assert_eq!(json["people"][0]["status"], "tentative");
    assert_eq!(json["people"][0]["organizer"], true);
    assert!(json.get("place").is_none() && json.get("calendar").is_none());
    assert!(json["people"][0].get("detail").is_none());
    assert_eq!(serde_json::from_value::<Block>(json).unwrap(), block);
}

#[test]
fn an_input_with_modes_and_suggestions_reads_back() {
    let block = Block::Input(Input {
        id: "note".into(),
        placeholder: "Add a note".into(),
        submit: "Add".into(),
        multiline: true,
        suggestions: vec![Suggestion { label: "Sounds good".into(), text: "Sounds good!".into() }],
        modes: vec![
            InputMode {
                id: "note".into(),
                label: "Note".into(),
                placeholder: "Add a note".into(),
                submit: "Add".into(),
            },
            InputMode {
                id: "ask".into(),
                label: "Ask".into(),
                placeholder: "Ask about the meeting so far".into(),
                submit: "Ask".into(),
            },
        ],
        tucked: true,
        busy: false,
        error: None,
    });
    let json = serde_json::to_value(&block).unwrap();
    assert_eq!(json["type"], "input");
    assert_eq!(json["multiline"], true);
    assert_eq!(json["modes"][1]["id"], "ask");
    assert_eq!(json["suggestions"][0]["label"], "Sounds good");
    assert_eq!(json["tucked"], true);
    assert!(json.get("error").is_none());
    assert_eq!(serde_json::from_value::<Block>(json).unwrap(), block);

    let bare: Block = serde_json::from_value(serde_json::json!({
        "type": "input", "id": "reply", "placeholder": "Reply", "submit": "Send",
    }))
    .unwrap();
    let Block::Input(input) = bare else { panic!("not an input") };
    assert!(input.modes.is_empty() && input.suggestions.is_empty());
    assert!(!input.multiline && !input.busy && !input.tucked && input.error.is_none());
    let json = serde_json::to_value(Block::Input(input)).unwrap();
    assert!(json.get("tucked").is_none(), "a box that is not tucked says nothing of it");
}

#[test]
fn every_block_is_named_as_the_page_names_it() {
    let blocks = [
        (Block::Activity { mode: Mode::Working, label: None, tool: None }, "activity"),
        (Block::Conversation { turns: Vec::new() }, "conversation"),
        (Block::People { heading: None, people: Vec::new(), folded: false }, "people"),
        (Block::Text { heading: None, text: "x".into(), folded: false }, "text"),
        (Block::Quote { label: None, text: "x".into() }, "quote"),
        (
            Block::List(Section { heading: "To raise".into(), items: Vec::new(), folded: true }),
            "list",
        ),
        (Block::Proposals { heading: None, items: Vec::new() }, "proposals"),
        (Block::Voices { heading: None, voices: Vec::new() }, "voices"),
        (Block::LeftOut { items: Vec::new(), added: None }, "leftOut"),
        (Block::Choices { prompt: None, choices: Vec::new() }, "choices"),
        (Block::Clock { since_ms: 1_700_000_000_000, label: None }, "clock"),
        (
            Block::Task(TaskCard {
                title: "Send the deck".into(),
                detail: None,
                due: Some("Fri".into()),
                done: false,
                check: None,
            }),
            "task",
        ),
        (Block::Note(NoteCard { title: "Notes".into(), excerpt: None, detail: None }), "note"),
    ];
    for (block, name) in blocks {
        let json = serde_json::to_value(&block).unwrap();
        assert_eq!(json["type"], name);
        assert_eq!(serde_json::from_value::<Block>(json).unwrap(), block, "{name}");
    }
    let clock = serde_json::to_value(Block::Clock { since_ms: 5, label: None }).unwrap();
    assert_eq!(clock, serde_json::json!({ "type": "clock", "sinceMs": 5 }));
    let activity = serde_json::to_value(Block::Activity {
        mode: Mode::Working,
        label: None,
        tool: Some(ToolUse {
            name: "search_mail".into(),
            label: "Searching your mail…".into(),
            icon: ToolIcon::Mail,
        }),
    })
    .unwrap();
    assert_eq!(activity["mode"], "working");
    assert_eq!(activity["tool"]["icon"], "mail");
}

#[test]
fn a_conversation_keeps_who_said_what() {
    let block = Block::Conversation {
        turns: vec![
            Turn { who: Speaker::You, name: None, text: "Move it to 3".into(), pending: false },
            Turn {
                who: Speaker::Assistant,
                name: Some("Ada".into()),
                text: "Done".into(),
                pending: true,
            },
        ],
    };
    let json = serde_json::to_value(&block).unwrap();
    assert_eq!(json["turns"][0]["who"], "you");
    assert!(json["turns"][0].get("name").is_none());
    assert_eq!(json["turns"][1]["who"], "assistant");
    assert_eq!(json["turns"][1]["pending"], true);
    assert_eq!(serde_json::from_value::<Block>(json).unwrap(), block);
}

#[test]
fn an_expiry_is_written_in_the_names_the_page_reads() {
    let mut panel = card("mail:1");
    panel.expires = Some(Expiry {
        after_ms: 45_000,
        action: "expire".into(),
        remaining_ms: 12_000,
        held: true,
    });
    let json = serde_json::to_value(&panel).unwrap();
    assert_eq!(
        json["expires"],
        serde_json::json!({ "afterMs": 45000, "action": "expire", "remainingMs": 12000, "held": true })
    );
    let owned: Expiry =
        serde_json::from_value(serde_json::json!({ "afterMs": 30000, "action": "expire" }))
            .unwrap();
    assert_eq!((owned.remaining_ms, owned.held), (0, false), "the hub's to fill in");
}

#[test]
fn a_level_goes_out_under_the_names_the_page_listens_for() {
    let json = serde_json::to_value(PanelLevel { id: "talk", level: 0.5 }).unwrap();
    assert_eq!(json, serde_json::json!({ "id": "talk", "level": 0.5 }));
}

fn ids(stack: &[Panel]) -> Vec<&str> {
    stack.iter().map(|p| p.id.as_str()).collect()
}

#[test]
fn a_new_card_goes_to_the_bottom() {
    let mut stack = Vec::new();
    assert!(put(&mut stack, card("a")));
    assert!(put(&mut stack, card("b")));
    assert!(put(&mut stack, card("c")));
    assert_eq!(ids(&stack), ["a", "b", "c"]);
}

#[test]
fn a_card_shown_again_is_replaced_where_it_is() {
    let mut stack = vec![card("a"), card("b"), card("c")];
    let mut again = card("b");
    again.title = "Moved to 11".into();
    assert!(put(&mut stack, again));
    assert_eq!(ids(&stack), ["a", "b", "c"], "the order is the order they were first shown");
    assert_eq!(stack[1].title, "Moved to 11");
}

#[test]
fn a_card_shown_again_unchanged_is_no_change() {
    let mut stack = vec![card("a"), card("b")];
    assert!(!put(&mut stack, card("a")), "nothing to publish");
    assert_eq!(ids(&stack), ["a", "b"]);
}

#[test]
fn changing_a_card_that_is_not_up_does_nothing() {
    let mut stack = vec![card("a")];
    let mut called = false;
    assert_eq!(change(&mut stack, "gone", |_| called = true), None);
    assert!(!called);
    assert_eq!(stack, vec![card("a")]);
}

#[test]
fn changing_a_card_says_whether_anything_changed() {
    let mut stack = vec![card("a"), card("b")];
    assert_eq!(change(&mut stack, "b", |p| p.count = Some("12s".into())), Some(true));
    assert_eq!(stack[1].count.as_deref(), Some("12s"));
    assert_eq!(change(&mut stack, "b", |p| p.count = Some("12s".into())), Some(false));
    assert_eq!(change(&mut stack, "b", |_| {}), Some(false));
    assert_eq!(ids(&stack), ["a", "b"]);
}

#[test]
fn a_card_cannot_change_its_own_id() {
    let mut stack = vec![card("a"), card("b")];
    let outcome = change(&mut stack, "a", |p| {
        p.id = "b".into();
        p.title = "Not the same".into();
    });
    assert_eq!(outcome, Some(true));
    assert_eq!(ids(&stack), ["a", "b"]);
    assert_eq!(stack[0].title, "Not the same");
    // Only the id was tried: that alone is no change.
    assert_eq!(change(&mut stack, "a", |p| p.id = "z".into()), Some(false));
    assert_eq!(ids(&stack), ["a", "b"]);
}

#[test]
fn taking_a_card_down_keeps_the_rest_in_order() {
    let mut stack = vec![card("a"), card("b"), card("c")];
    assert!(take(&mut stack, "b"));
    assert_eq!(ids(&stack), ["a", "c"]);
    assert!(!take(&mut stack, "b"), "already down: nothing to publish");
    assert!(!take(&mut stack, "nobody"));
    assert_eq!(ids(&stack), ["a", "c"]);
}

#[test]
fn taking_down_an_owners_cards_leaves_the_others() {
    let mut talk = card("talk");
    talk.owner = Owner::Talk;
    let mut typing = card("voice-typing");
    typing.owner = Owner::VoiceTyping;
    let mut stack = vec![card("a"), talk, card("b"), typing];
    assert!(take_owner(&mut stack, Owner::Meeting));
    assert_eq!(ids(&stack), ["talk", "voice-typing"]);
    assert!(!take_owner(&mut stack, Owner::Meeting), "none left: nothing to publish");
    assert!(take_owner(&mut stack, Owner::Talk));
    assert_eq!(ids(&stack), ["voice-typing"]);
}

#[test]
fn at_most_three_are_drawn_and_the_rest_are_counted() {
    let stack: Vec<Panel> = (0..5).map(|n| card(&format!("c{n}"))).collect();
    assert_eq!(ids(shown(&stack)), ["c0", "c1", "c2"]);
    assert_eq!(hidden(&stack), 2);
    assert_eq!(ids(shown(&stack[..2])), ["c0", "c1"]);
    assert_eq!(hidden(&stack[..2]), 0);
    assert_eq!(hidden(&stack[..MAX_SHOWN]), 0);
    assert!(shown(&[]).is_empty());
    assert_eq!(hidden(&[]), 0);
}

#[test]
fn taking_the_top_card_down_draws_the_one_that_waited() {
    let mut stack: Vec<Panel> = (0..4).map(|n| card(&format!("c{n}"))).collect();
    assert_eq!(hidden(&stack), 1);
    assert!(take(&mut stack, "c0"));
    assert_eq!(ids(shown(&stack)), ["c1", "c2", "c3"]);
    assert_eq!(hidden(&stack), 0);
}

#[test]
fn a_level_is_whole_per_cents_and_never_leaves_the_meter() {
    assert_eq!(per_cent(0.0), 0);
    assert_eq!(per_cent(0.5), 50);
    assert_eq!(per_cent(0.504), 50);
    assert_eq!(per_cent(0.506), 51);
    assert_eq!(per_cent(1.0), 100);
    assert_eq!(per_cent(7.0), 100);
    assert_eq!(per_cent(-3.0), 0);
    assert_eq!(per_cent(f32::NAN), 0);
    assert_eq!(per_cent(f32::INFINITY), 100);
    assert_eq!(per_cent(f32::NEG_INFINITY), 0);
}

fn metered(id: &str) -> Panel {
    let mut panel = card(id);
    panel.meter = true;
    panel
}

#[test]
fn only_a_card_with_a_meter_hears_levels() {
    let panels = Panels::default();
    panels.with(|stack| {
        put(stack, card("plain"));
        put(stack, metered("talk"));
    });
    assert!(!panels.heard("plain", 40), "no meter");
    assert!(!panels.heard("gone", 40), "not up");
    assert!(panels.heard("talk", 40));
}

#[test]
fn a_level_that_has_not_moved_is_not_sent_again() {
    let panels = Panels::default();
    panels.with(|stack| {
        put(stack, metered("talk"));
    });
    assert!(panels.heard("talk", 0), "the first, even if it is silence");
    assert!(!panels.heard("talk", 0));
    assert!(panels.heard("talk", 1));
    assert!(!panels.heard("talk", 1));
    assert!(panels.heard("talk", 0));
}

#[test]
fn a_new_stack_lets_the_same_level_through_once_more() {
    let panels = Panels::default();
    panels.with(|stack| {
        put(stack, metered("talk"));
    });
    assert!(panels.heard("talk", 30));
    assert!(!panels.heard("talk", 30));
    panels.forget_level();
    assert!(panels.heard("talk", 30), "a meter drawn afresh starts at nothing");
}

#[test]
fn two_meters_do_not_hide_each_others_levels() {
    let panels = Panels::default();
    panels.with(|stack| {
        put(stack, metered("a"));
        put(stack, metered("b"));
    });
    assert!(panels.heard("a", 30));
    assert!(panels.heard("b", 30));
    assert!(panels.heard("a", 30), "b was heard since");
}

#[test]
fn the_theme_is_kept_and_a_repeat_is_no_change() {
    let panels = Panels::default();
    assert_eq!(panels.theme(), None);
    assert!(panels.set_theme(Some("dusk".into())));
    assert!(!panels.set_theme(Some("dusk".into())), "nothing to send");
    assert_eq!(panels.theme().as_deref(), Some("dusk"));
    assert!(panels.set_theme(None));
    assert_eq!(panels.theme(), None);
}

#[test]
fn many_wakes_are_one_job() {
    let mut batch = Batch::default();
    assert_eq!(batch, Batch { stack: false, levels: Vec::new() });
    batch.add(Wake::Stack);
    batch.add(Wake::Stack);
    batch.add(Wake::Stack);
    assert!(batch.stack);
    assert!(batch.levels.is_empty());
}

#[test]
fn only_the_latest_level_of_each_meter_is_kept() {
    let mut batch = Batch::default();
    batch.add(Wake::Level("talk".into(), 0.1));
    batch.add(Wake::Level("typing".into(), 0.5));
    batch.add(Wake::Level("talk".into(), 0.3));
    batch.add(Wake::Level("talk".into(), 0.2));
    assert!(!batch.stack);
    assert_eq!(batch.levels, [("talk".to_string(), 0.2), ("typing".to_string(), 0.5)]);
}

/// Many threads changing the stack and waking the worker as `publish`
/// does -- change, then wake, with nothing between that orders them --
/// and the worker drawing whatever the stack is when it gets to it. The
/// last thing drawn is the final stack, however they interleave: the
/// order in which two callers' wakes arrive is not the order in which
/// their changes were made, and does not have to be.
#[test]
fn the_last_state_drawn_is_the_last_state_there_is() {
    for round in 0..20 {
        let panels = Arc::new(Panels::default());
        let drawn: Arc<Mutex<Vec<Panel>>> = Arc::default();
        let tx = {
            let (panels, drawn) = (panels.clone(), drawn.clone());
            start(move |batch| {
                if batch.stack {
                    *drawn.lock().unwrap() = panels.read(<[Panel]>::to_vec);
                }
            })
        };
        let threads: Vec<_> = (0..4)
            .map(|t| {
                let (panels, tx) = (panels.clone(), tx.clone());
                std::thread::spawn(move || {
                    for n in 0..100 {
                        let id = format!("card{}", (t + n) % 3);
                        let changed = panels.with(|stack| {
                            if (n + round) % 3 == 0 {
                                take(stack, &id)
                            } else {
                                let mut panel = card(&id);
                                panel.title = format!("{t}:{n}");
                                put(stack, panel)
                            }
                        });
                        if changed {
                            let _ = tx.send(Wake::Stack);
                        }
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let last = panels.read(<[Panel]>::to_vec);
        let wait = Instant::now();
        while *drawn.lock().unwrap() != last {
            assert!(
                wait.elapsed() < Duration::from_secs(10),
                "round {round}: the last state drawn is not the last there is"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

// ---- the clocks ----

fn expiring(id: &str, after_ms: u64, action: &str) -> Panel {
    let mut panel = card(id);
    panel.expires = Some(Expiry { after_ms, action: action.into(), remaining_ms: 0, held: false });
    panel
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn a_clock_counts_from_when_its_expiry_first_appears() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack = vec![card("plain"), expiring("mail:1", 1000, "expire")];
    clocks.sync(&stack, t0);
    assert_eq!(clocks.next(), Some(t0 + ms(1000)));
    // The card changed in other ways since: the count goes on.
    stack[1].title = "Re: lunch".into();
    clocks.sync(&stack, t0 + ms(400));
    assert_eq!(clocks.next(), Some(t0 + ms(1000)));
    // An expiry given to a card already up counts from then.
    stack[0].expires = expiring("plain", 300, "expire").expires;
    clocks.sync(&stack, t0 + ms(500));
    assert_eq!(clocks.next(), Some(t0 + ms(800)));
}

#[test]
fn a_changed_expiry_starts_the_count_again() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack = vec![expiring("notes:1", 1000, "expire")];
    clocks.sync(&stack, t0);
    stack[0].expires.as_mut().unwrap().after_ms = 2000;
    clocks.sync(&stack, t0 + ms(500));
    assert_eq!(clocks.next(), Some(t0 + ms(2500)), "a new time");
    stack[0].expires.as_mut().unwrap().action = "goAway".into();
    clocks.sync(&stack, t0 + ms(700));
    assert_eq!(clocks.next(), Some(t0 + ms(2700)), "a new action");
    // What the hub fills in is not the owner's to change: it does not
    // start the count again.
    stack[0].expires.as_mut().unwrap().remaining_ms = 5;
    clocks.sync(&stack, t0 + ms(900));
    assert_eq!(clocks.next(), Some(t0 + ms(2700)));
}

#[test]
fn a_clock_goes_with_its_expiry_or_its_card() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack = vec![expiring("a", 1000, "expire"), expiring("b", 2000, "expire")];
    clocks.sync(&stack, t0);
    stack[0].expires = None;
    clocks.sync(&stack, t0);
    assert_eq!(clocks.next(), Some(t0 + ms(2000)), "a's expiry was taken away");
    assert!(take(&mut stack, "b"));
    clocks.sync(&stack, t0);
    assert_eq!(clocks.next(), None, "b was taken down");
    assert!(clocks.running.is_empty());
}

#[test]
fn a_renderer_that_reloads_lets_go_of_every_hold() {
    let start = Instant::now();
    let mut clocks = Clocks::default();
    let mut card = card("mail:1");
    card.expires =
        Some(Expiry { after_ms: 10_000, action: "expire".into(), remaining_ms: 0, held: false });
    clocks.sync(std::slice::from_ref(&card), start);
    assert!(clocks.hold("mail:1", true, start + Duration::from_secs(2)));
    assert_eq!(clocks.next(), None, "held: nothing counts down");
    assert!(clocks.release_all(start + Duration::from_secs(60)));
    assert_eq!(
        clocks.next(),
        Some(start + Duration::from_secs(68)),
        "counting again from where it stopped, with eight seconds left"
    );
    assert!(!clocks.release_all(start + Duration::from_secs(61)), "nothing left to let go");
}

#[test]
fn holding_a_card_stops_its_clock_and_the_time_is_given_back() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let stack = vec![expiring("mail:1", 1000, "expire")];
    clocks.sync(&stack, t0);
    assert!(clocks.hold("mail:1", true, t0 + ms(300)));
    assert_eq!(clocks.next(), None, "nothing runs out while it is read");
    assert!(!clocks.hold("mail:1", true, t0 + ms(400)), "already held");
    assert!(clocks.hold("mail:1", false, t0 + ms(800)));
    // 700 were left when it was held, counted from when it was let go.
    assert_eq!(clocks.next(), Some(t0 + ms(1500)));
    assert!(!clocks.hold("mail:1", false, t0 + ms(900)), "already let go");
    assert_eq!(clocks.next(), Some(t0 + ms(1500)));
}

#[test]
fn a_card_held_when_its_expiry_appears_starts_with_its_clock_stopped() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack = vec![card("ask:1")];
    clocks.sync(&stack, t0);
    assert!(!clocks.hold("ask:1", true, t0), "no clock to stop yet");
    stack[0].expires = expiring("ask:1", 500, "later").expires;
    clocks.sync(&stack, t0 + ms(100));
    assert_eq!(clocks.next(), None);
    assert!(clocks.hold("ask:1", false, t0 + ms(1000)));
    assert_eq!(clocks.next(), Some(t0 + ms(1500)));
}

#[test]
fn a_card_taken_down_while_held_is_not_held_when_it_comes_back() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack = vec![expiring("mail:1", 1000, "expire")];
    clocks.sync(&stack, t0);
    clocks.hold("mail:1", true, t0);
    stack.clear();
    clocks.sync(&stack, t0);
    stack.push(expiring("mail:1", 1000, "expire"));
    clocks.sync(&stack, t0 + ms(10));
    assert_eq!(clocks.next(), Some(t0 + ms(1010)));
}

#[test]
fn the_next_deadline_is_the_earliest_of_the_clocks_counting() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let stack = vec![
        expiring("a", 1000, "expire"),
        expiring("b", 500, "expire"),
        expiring("c", 3000, "expire"),
    ];
    clocks.sync(&stack, t0);
    assert_eq!(clocks.next(), Some(t0 + ms(500)));
    clocks.hold("b", true, t0 + ms(100));
    assert_eq!(clocks.next(), Some(t0 + ms(1000)), "b is being read");
    clocks.hold("a", true, t0 + ms(100));
    assert_eq!(clocks.next(), Some(t0 + ms(3000)));
}

#[test]
fn a_clock_that_ran_out_tells_its_owner_once() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let stack = vec![expiring("b", 500, "later"), expiring("a", 500, "expire")];
    clocks.sync(&stack, t0);
    assert!(clocks.due(t0 + ms(499)).is_empty());
    assert_eq!(
        clocks.due(t0 + ms(500)),
        [("a".to_string(), "expire".to_string()), ("b".to_string(), "later".to_string())]
    );
    assert!(clocks.due(t0 + ms(5000)).is_empty(), "told once");
    assert_eq!(clocks.next(), None, "nothing left counting");
    assert!(clocks.ran_out("a") && clocks.ran_out("b"));
    // Synced again unchanged, it is still the clock that ran out.
    clocks.sync(&stack, t0 + ms(600));
    assert!(clocks.ran_out("a"));
    assert!(clocks.due(t0 + ms(5000)).is_empty());
}

#[test]
fn an_owner_that_gives_the_card_more_time_keeps_it() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack = vec![expiring("notes:1", 500, "expire")];
    clocks.sync(&stack, t0);
    clocks.due(t0 + ms(500));
    stack[0].expires = expiring("notes:1", 4000, "close").expires;
    clocks.sync(&stack, t0 + ms(510));
    assert!(!clocks.ran_out("notes:1"), "not to be taken down");
    assert_eq!(clocks.next(), Some(t0 + ms(4510)));
    stack[0].expires = None;
    clocks.sync(&stack, t0 + ms(520));
    assert!(!clocks.ran_out("notes:1"), "kept up with no expiry at all");
}

#[test]
fn a_held_card_is_never_due() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    clocks.sync(&[expiring("a", 100, "expire")], t0);
    clocks.hold("a", true, t0 + ms(50));
    assert!(clocks.due(t0 + ms(10_000)).is_empty());
}

#[test]
fn the_renderers_are_told_the_time_left_and_the_owners_copy_is_untouched() {
    let t0 = Instant::now();
    let panels = Panels::default();
    panels.with(|stack| {
        put(stack, expiring("mail:1", 1000, "expire"));
        put(stack, card("plain"));
    });
    let drawn = panels.drawn(Instant::now() + ms(1));
    let expiry = drawn[0].expires.as_ref().unwrap();
    assert!(expiry.remaining_ms <= 1000 && expiry.remaining_ms > 0);
    assert!(!expiry.held);
    assert!(drawn[1].expires.is_none(), "a card that does not go has nothing filled in");
    // The owner's copy is as the owner put it, so putting it again is no
    // change and does not start the count again.
    assert_eq!(panels.read(|stack| stack[0].expires.as_ref().unwrap().remaining_ms), 0);
    let before = panels.next_deadline();
    assert!(!panels.with(|stack| put(stack, expiring("mail:1", 1000, "expire"))));
    assert_eq!(panels.next_deadline(), before);

    assert!(panels.hold("mail:1", true, t0 + ms(400)));
    assert!(!panels.hold("plain", true, t0 + ms(400)), "no clock: nothing to tell");
    assert!(!panels.hold("gone", true, t0 + ms(400)), "not up");
    let drawn = panels.drawn(t0 + ms(5000));
    let expiry = drawn[0].expires.as_ref().unwrap();
    assert!(expiry.held);
    // The clock started a moment after `t0` and stopped at 400 ms past it.
    assert!((600..=1000).contains(&expiry.remaining_ms), "{}", expiry.remaining_ms);
    let later = panels.drawn(t0 + ms(9000));
    assert_eq!(later[0].expires, drawn[0].expires, "no time passes while it is held");
}

#[test]
fn the_clocks_follow_the_stack_however_it_is_changed() {
    let panels = Panels::default();
    panels.with(|stack| put(stack, expiring("a", 60_000, "expire")));
    assert!(panels.next_deadline().is_some());
    panels.with(|stack| take(stack, "a"));
    assert_eq!(panels.next_deadline(), None);
    panels.with(|stack| *stack = vec![expiring("b", 60_000, "expire")]);
    assert!(panels.next_deadline().is_some());
    assert!(panels.due(Instant::now()).is_empty());
}

#[test]
fn a_card_waiting_under_more_does_not_count_down_until_it_is_drawn() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack: Vec<Panel> =
        (0..4).map(|n| expiring(&format!("mail:{n}"), 1000, "expire")).collect();
    clocks.sync(&stack, t0);
    let due = clocks.due(t0 + ms(1000));
    assert_eq!(due.len(), MAX_SHOWN, "the three drawn ran out: {due:?}");
    assert!(due.iter().all(|(id, _)| id != "mail:3"), "the fourth was never drawn");
    assert_eq!(clocks.next(), None, "nothing else is counting");
    assert!(clocks.due(t0 + ms(60_000)).is_empty(), "however long it waits");
    // The first goes, and the one that waited is drawn, with all its time.
    assert!(take(&mut stack, "mail:0"));
    clocks.sync(&stack, t0 + ms(61_000));
    assert_eq!(clocks.next(), Some(t0 + ms(62_000)));
    assert_eq!(clocks.due(t0 + ms(62_000)), [("mail:3".to_string(), "expire".to_string())]);
}

#[test]
fn a_waiting_card_let_go_stays_stopped_and_shows_its_whole_time() {
    let t0 = Instant::now();
    let mut clocks = Clocks::default();
    let mut stack = vec![card("talk"), card("recording"), card("ask"), card("mail:1")];
    stack[3].expires = expiring("mail:1", 45_000, "expire").expires;
    clocks.sync(&stack, t0);
    // A stray hold, or every hold let go when a page reloads.
    clocks.hold("mail:1", true, t0 + ms(10));
    clocks.hold("mail:1", false, t0 + ms(20));
    assert!(!clocks.release_all(t0 + ms(30)));
    assert_eq!(clocks.next(), None);
    let mut drawn = stack[3].clone();
    clocks.fill(&mut drawn, t0 + ms(30_000));
    assert_eq!(drawn.expires.as_ref().map(|e| e.remaining_ms), Some(45_000));
    // Drawn, it counts; held there, it stops as any card does.
    assert!(take(&mut stack, "ask"));
    clocks.sync(&stack, t0 + ms(40_000));
    assert_eq!(clocks.next(), Some(t0 + ms(85_000)));
    assert!(clocks.hold("mail:1", true, t0 + ms(41_000)));
    assert_eq!(clocks.next(), None);
}

#[test]
fn a_card_is_held_while_it_is_read_and_not_once_it_goes() {
    let panels = Panels::default();
    panels.with(|stack| put(stack, card("talk")));
    assert!(!panels.held("talk"));
    panels.hold("talk", true, Instant::now());
    assert!(panels.held("talk"), "held, with no clock to stop");
    assert!(!panels.held("mail:1"));
    panels.hold("talk", false, Instant::now());
    assert!(!panels.held("talk"));
    panels.hold("talk", true, Instant::now());
    panels.with(|stack| take(stack, "talk"));
    assert!(!panels.held("talk"), "a card taken down is held by nobody");
}

#[test]
fn the_alarm_wakes_for_a_ring_or_a_deadline() {
    let alarm = Arc::new(Alarm::new());
    // A deadline that has passed: no wait at all.
    let seen = alarm.rung();
    alarm.wait(seen, Some(Instant::now()));
    // A ring before the wait began is not missed.
    alarm.ring();
    alarm.wait(seen, None);
    // A ring from elsewhere ends a wait with no deadline.
    let seen = alarm.rung();
    let ringer = {
        let alarm = alarm.clone();
        std::thread::spawn(move || {
            std::thread::sleep(ms(20));
            alarm.ring();
        })
    };
    let began = Instant::now();
    alarm.wait(seen, Some(began + Duration::from_secs(30)));
    assert!(began.elapsed() < Duration::from_secs(30), "woken by the ring");
    ringer.join().unwrap();
    // And a deadline ends one with no ring.
    let seen = alarm.rung();
    let began = Instant::now();
    alarm.wait(seen, Some(began + ms(30)));
    assert!(began.elapsed() >= ms(30));
}
