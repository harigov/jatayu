//! The words the prompts are held to, where one of them is the dream's. The
//! seal labels are pinned in jatayu-core's test of the same name.

#[test]
fn the_plan_prompts_speak_of_attention_plans_and_sessions() {
    use jatayu_core::agent::proactive::prompts::{KICKOFF, PLANS, PLAYBOOK};
    for text in [PLAYBOOK, PLANS, KICKOFF] {
        assert!(text.contains("attention"), "attention is named");
    }
    for text in [PLAYBOOK, KICKOFF] {
        assert!(text.contains("write_plan"), "plans are written with write_plan");
        assert!(text.contains("plan_sessions"), "sessions are written with plan_sessions");
    }
    assert!(PLAYBOOK.contains("## Goals with plans"));
    assert!(PLAYBOOK.contains("How did it go?"));
    let night = jatayu_assistant::dream::instructions(jatayu_core::routine::DreamScope::Day);
    assert!(night.contains("Work on the goals with plans"));
    assert!(night.contains("## Goals I'm helping with"));
    assert!(night.contains("How did it go?"));
}
