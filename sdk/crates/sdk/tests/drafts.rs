//! Local-only chat composer drafts.

mod common;

use common::*;
use foundation_proto::chat_drafts::{ClearChatDraft, DraftDone, GetChatDraft, SaveChatDraft};
use foundation_test_support::Person;

#[tokio::test(flavor = "multi_thread")]
async fn chat_drafts_save_read_and_clear_locally() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    phone.offline().await;

    let empty: foundation_proto::chat_drafts::ChatDraft = phone
        .call(
            "chat_drafts/Get",
            GetChatDraft {
                conversation_id: "conv-1".into(),
                thread_id: "main".into(),
            },
        )
        .await
        .unwrap();
    assert!(empty.text.is_empty());

    let _: DraftDone = phone
        .call(
            "chat_drafts/Save",
            SaveChatDraft {
                conversation_id: "conv-1".into(),
                thread_id: "main".into(),
                text: "Draft reply".into(),
            },
        )
        .await
        .unwrap();

    let saved: foundation_proto::chat_drafts::ChatDraft = phone
        .call(
            "chat_drafts/Get",
            GetChatDraft {
                conversation_id: "conv-1".into(),
                thread_id: "main".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(saved.text, "Draft reply");

    let _: DraftDone = phone
        .call(
            "chat_drafts/Clear",
            ClearChatDraft {
                conversation_id: "conv-1".into(),
                thread_id: "main".into(),
            },
        )
        .await
        .unwrap();

    let cleared: foundation_proto::chat_drafts::ChatDraft = phone
        .call(
            "chat_drafts/Get",
            GetChatDraft {
                conversation_id: "conv-1".into(),
                thread_id: "main".into(),
            },
        )
        .await
        .unwrap();
    assert!(cleared.text.is_empty());
}
