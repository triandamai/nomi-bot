mod common;

use async_trait::async_trait;
use common::Harness;
use nomibot_core::*;
use nomibot_engine::{base_name, EngineConfig, NomiBotEngine};
use nomibot_llm::{FakeLlmProvider, LlmError, LlmEventStream, LlmProvider, LlmRequest};
use std::sync::Arc;

fn member(name: &str, purpose: &str, base: CrewBase) -> Command {
    Command::CreateCrewMember {
        draft: CrewMemberDraft {
            name: name.into(),
            purpose: purpose.into(),
            base,
            avatar_seed: "circle:sky".into(),
            accent_color: "#2563EB".into(),
            model: None,
        },
    }
}

async fn create(h: &Harness, name: &str, purpose: &str, base: CrewBase) -> AgentProfile {
    let id = h.create(member(name, purpose, base)).await;
    h.engine.storage.get_agent(&id).unwrap().unwrap()
}

#[tokio::test]
async fn scout_picks_the_specialist_a_new_crew_member_is_built_on() {
    let provider = Arc::new(FakeLlmProvider::from_texts(["visual-designer"]));
    let h = Harness::with_provider(provider.clone()).await;
    let agent = create(&h, "Pixel", "Make my shop look lovely", CrewBase::Scout).await;

    assert_eq!(agent.title, "Visual Designer");
    let base = agent.base_soul_id.unwrap();
    assert_eq!(base_name(&base), Some("Visual Designer"));
    assert!(agent.system_soul.starts_with("You are a visual designer."));
    assert!(agent.system_soul.contains("Pixel"));
    assert!(agent.system_soul.contains("Make my shop look lovely"));
    assert_eq!(agent.avatar_seed, "circle:sky");
    assert_eq!(agent.permission_level, PermissionLevel::Confined);

    let requests = provider.requests();
    assert_eq!(requests.len(), 1);
    assert!(requests[0].tools.is_empty(), "choosing needs no tools");
    assert!(requests[0].system.contains("engineer"));
    // Asking Scout is not a conversation with Scout.
    let thread = h.engine.storage.ensure_main_thread("scout").unwrap();
    let chat = h
        .engine
        .storage
        .list_messages("scout", &thread, 10)
        .unwrap();
    assert!(chat.is_empty());
}

#[tokio::test]
async fn general_is_used_as_asked_without_asking_scout() {
    let provider = Arc::new(FakeLlmProvider::from_texts(["engineer"]));
    let h = Harness::with_provider(provider.clone()).await;
    let agent = create(&h, "Buddy", "Fix bugs in my code", CrewBase::General).await;
    assert_eq!(agent.title, "General helper");
    assert!(agent.system_soul.contains("Fix bugs in my code"));

    let blank = create(&h, "Blank", "  ", CrewBase::Scout).await;
    assert_eq!(blank.title, "General helper");
    assert!(provider.requests().is_empty());
}

#[tokio::test]
async fn scout_may_say_that_no_specialist_fits() {
    let h = Harness::new(&["`general`."]).await;
    let agent = create(&h, "Buddy", "Design my garden code", CrewBase::Scout).await;
    assert_eq!(agent.title, "General helper");
}

#[tokio::test]
async fn an_unusable_answer_falls_back_to_the_words_in_the_request() {
    // Nothing configured, a list instead of a choice, and a role that does not exist.
    for reply in [
        "No LLM provider key is configured yet.",
        "engineer or copywriter",
        "administrator",
    ] {
        let h = Harness::new(&[reply; 3]).await;
        for (purpose, title) in [
            ("Fix bugs in my Python code", "Engineer"),
            ("Design a logo and posters", "Visual Designer"),
            ("Water reminders for my plants", "General helper"),
        ] {
            let agent = create(&h, "Someone", purpose, CrewBase::Scout).await;
            assert_eq!(agent.title, title, "{reply}: {purpose}");
        }
    }
    // The provider fails outright.
    let h = Harness::new(&[]).await;
    let agent = create(&h, "Rio", "Riset pasar kopi", CrewBase::Scout).await;
    assert_eq!(agent.title, "Researcher");
}

struct Silent;

#[async_trait]
impl LlmProvider for Silent {
    async fn complete_stream(&self, _: LlmRequest) -> Result<LlmEventStream, LlmError> {
        std::future::pending().await
    }
    fn model_label(&self) -> &str {
        "silent"
    }
    fn context_window(&self) -> u32 {
        1_000
    }
}

#[tokio::test(start_paused = true)]
async fn a_scout_that_never_answers_does_not_block_creation() {
    let dir = tempfile::tempdir().unwrap();
    let engine = NomiBotEngine::open_in_memory_with_provider(
        EngineConfig {
            host_id: "h".into(),
            host_name: "h".into(),
            data_dir: dir.path().to_path_buf(),
            listen_addr: "127.0.0.1:0".into(),
        },
        Arc::new(Silent),
    )
    .unwrap();
    let command = member("Koda", "Write code", CrewBase::Scout);
    engine
        .dispatch_command(common::envelope(command))
        .await
        .unwrap();
    let agents = engine.storage.list_agents().unwrap();
    assert_eq!(
        agents.iter().find(|a| a.name == "Koda").unwrap().title,
        "Engineer"
    );
}

#[tokio::test]
async fn a_new_member_uses_the_main_model_unless_one_is_chosen() {
    let h = Harness::new(&[]).await;
    let main = h.engine.storage.get_agent("atlas").unwrap().unwrap();
    let agent = create(&h, "Buddy", "", CrewBase::General).await;
    assert_eq!(
        (agent.runtime_kind, &agent.provider_id, &agent.model_id),
        (main.runtime_kind, &main.provider_id, &main.model_id)
    );

    let Command::CreateCrewMember { mut draft } = member("Claude", "", CrewBase::General) else {
        unreachable!()
    };
    draft.model = Some(AgentModel {
        runtime_kind: AgentRuntimeKind::AcpCli,
        acp_flavor: Some(AcpFlavor::ClaudeCode),
        provider_id: None,
        model_id: "opus".into(),
    });
    let id = h.create(Command::CreateCrewMember { draft }).await;
    let agent = h.engine.storage.get_agent(&id).unwrap().unwrap();
    assert_eq!(agent.runtime_kind, AgentRuntimeKind::AcpCli);
    assert_eq!(agent.acp_flavor, Some(AcpFlavor::ClaudeCode));
    assert_eq!(agent.model_id, "opus");
}

#[tokio::test]
async fn removing_an_organization_keeps_crew_a_person_made() {
    let h = Harness::new(&["engineer"]).await;
    let agent = create(&h, "Koda", "Write code", CrewBase::Scout).await;
    h.run(Command::AddProjectAgent {
        project_id: h.project_id.clone(),
        agent_id: agent.id.clone(),
        role: "engineer".into(),
    })
    .await
    .unwrap();
    h.run(Command::DeleteOrganization {
        organization_id: h.organization_id.clone(),
        remove_unused_crew: true,
    })
    .await
    .unwrap();
    assert!(h.engine.storage.get_agent(&agent.id).unwrap().is_some());
}

#[tokio::test]
async fn names_and_descriptions_are_checked() {
    let h = Harness::new(&[]).await;
    let long = "x".repeat(MAX_PURPOSE_LEN + 1);
    for command in [
        member(" ", "Help", CrewBase::General),
        member(&"x".repeat(65), "Help", CrewBase::General),
        member("Koda", &long, CrewBase::General),
    ] {
        assert!(h.run(command).await.is_err());
    }
}
