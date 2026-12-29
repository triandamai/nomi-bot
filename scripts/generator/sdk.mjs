// The device's part and its test.
import { check, checked, isString } from './backend.mjs';
import { draftValues, rowHelpers, secondValue } from './samples.mjs';

export const cargo = ({ kebab }) => `[package]
name = "foundation-client-${kebab}"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[lints]
workspace = true

[dependencies]
foundation-engine.workspace = true
foundation-proto.workspace = true
async-trait.workspace = true
prost.workspace = true
`;

export function lib({ name, item, service, words, fields }) {
  const texts = fields.filter((field) => field.type === 'text');
  const optional = fields.filter((field) => field.optional);
  const usesChecks = optional.length > 0 || fields.some((field) => check(field, ''));

  // Read before the edit, which can't fail.
  const readFirst = fields.filter((field) => check(field, ''));
  const edits = fields.map((field) => {
    const given = check(field, '') ? field.name : `request.${field.name}`;
    const now = `record.${field.name}`;
    if (field.optional) return `${now} = if cleared("${field.name}") { None } else { ${given}.or(${isString(field) ? `${now}.take()` : now}) };`;
    return `${now} = ${given}.${isString(field) ? `unwrap_or_else(|| std::mem::take(&mut ${now}))` : `unwrap_or(${now})`};`;
  });
  const found = texts.map((field) =>
    field.optional ? `record.${field.name}.as_deref().is_some_and(has)` : `has(&record.${field.name})`);

  return `//! ${words} on the device.

use async_trait::async_trait;
use foundation_engine::{Answer, Context, Feature, Page, Result, SdkError, ServerRecord, Stored, ${usesChecks ? 'checks, ' : ''}now_ms};
use foundation_proto::${name}::*;
use prost::Message;

${texts.length ? '/// The same as on the server.\nconst LONGEST_TEXT: usize = 2_000;\n\n' : ''}pub struct ${service};

impl Stored for ${service} {
    type Record = ${item};

    const FEATURE: &'static str = "${name}";

    fn id(record: &${item}) -> &str {
        &record.id
    }

    fn workspace_id(record: &${item}) -> &str {
        &record.workspace_id
    }

    fn version(record: &${item}) -> i64 {
        record.version
    }

    fn set_version(record: &mut ${item}, version: i64) {
        record.version = version;
    }
}

impl ${service}Handler for ${service} {
    type Context = Context;
    type Error = SdkError;

    async fn create(&self, ctx: &Context, request: Create${item}) -> Result<${item}> {
        let record = ${item} {
            id: request.id.clone(),
            workspace_id: request.workspace_id.clone(),
            version: 0,
            updated_at_ms: now_ms(),
${fields.map((field) => `            ${field.name}: ${checked(field)},`).join('\n')}
        };
        ctx.records::<Self>().create(record, "Create", &request)
    }

    async fn update(&self, ctx: &Context, request: Update${item}) -> Result<${item}> {
${optional.length ? `        checks::cleared(&request.clear, &[${optional.map((field) => `"${field.name}"`).join(', ')}])?;\n` : ''}${readFirst.map((field) => `        let ${field.name} = ${checked(field, { given: true })};\n`).join('')}${optional.length ? '        let cleared = |name: &str| request.clear.iter().any(|other| other == name);\n' : ''}        let edit = |record: &mut ${item}| {
${edits.map((line) => `            ${line}`).join('\n')}
            record.updated_at_ms = now_ms();
        };
        ctx.records::<Self>()
            .update(&request.id, request.base_version, "Update", edit, |base_version| Update${item} {
                base_version,
                ..request.clone()
            })
    }

    async fn delete(&self, ctx: &Context, request: Delete${item}) -> Result<Deleted> {
        let version = ctx.records::<Self>().delete(&request.id, "Delete", &request)?;
        Ok(Deleted {
            id: request.id,
            version,
        })
    }

    /// What another device deleted isn't here any more, so that needs a connection.
    async fn restore(&self, ctx: &Context, request: Restore${item}) -> Result<${item}> {
        if let Some(record) = ctx.records::<Self>().restore(&request.id, "Restore", &request)? {
            return Ok(record);
        }
        ctx.remote(Self::FEATURE, "Restore", &request).await
    }

    async fn get(&self, ctx: &Context, request: Get${service}) -> Result<${item}List> {
        let found: Result<Vec<Option<${item}>>> = request.ids.iter().map(|id| ctx.records::<Self>().find(id)).collect();
        let items = found?
            .into_iter()
            .flatten()
            .filter(|record| record.workspace_id == request.workspace_id);
        Ok(${item}List {
            items: items.collect(),
            more: false,
        })
    }

    /// Newest first, all in one page.
    async fn list(&self, ctx: &Context, request: List${service}) -> Result<${item}List> {
        let mut items = ctx.records::<Self>().list(&request.workspace_id)?;
${texts.length ? `        let search = request.search.unwrap_or_default().trim().to_lowercase();
        let has = |text: &str| text.to_lowercase().contains(&search);
        items.retain(|record| search.is_empty() || ${found.join(' || ')});
` : ''}        items.reverse();
        Ok(${item}List { items, more: false })
    }
}

#[async_trait]
impl Feature for ${service} {
    fn name(&self) -> &'static str {
        Self::FEATURE
    }

    async fn call(&self, ctx: &Context, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>> {
        self.dispatch(ctx, method, payload).await
    }

    fn get(&self, workspace_id: &str, ids: Vec<String>) -> Vec<u8> {
        Get${service} {
            workspace_id: workspace_id.into(),
            ids,
        }
        .encode_to_vec()
    }

    fn list(&self, workspace_id: &str, after_id: Option<String>) -> Vec<u8> {
        List${service} {
            workspace_id: workspace_id.into(),
            after_id,
${texts.length ? '            search: None,\n' : ''}        }
        .encode_to_vec()
    }

    fn read_page(&self, answer: &[u8]) -> Result<Page> {
        let list = ${item}List::decode(answer)?;
        Ok(Page {
            records: list.items.iter().map(ServerRecord::new::<Self>).collect(),
            more: list.more,
        })
    }

    fn read_answer(&self, method: &str, answer: &[u8]) -> Result<Answer> {
        Ok(match method {
            "Delete" => Answer::Deleted {
                version: Deleted::decode(answer)?.version,
            },
            _ => Answer::Saved(ServerRecord::new::<Self>(&${item}::decode(answer)?)),
        })
    }

    fn rebase(&self, method: &str, payload: &[u8], version: i64) -> Result<Option<Vec<u8>>> {
        if method != "Update" {
            return Ok(None);
        }
        let request = Update${item} {
            base_version: version,
            ..Update${item}::decode(payload)?
        };
        Ok(Some(request.encode_to_vec()))
    }
}
`;
}

export function tests(feature) {
  const { name, item, service, fields, rows } = feature;
  const optional = fields.filter((field) => field.optional);
  const changed = fields.map((field) => `        ${field.name}: ${secondValue(field, 'record')},`).join('\n');
  const seen = fields.map((field) => `        ${field.name}: ${secondValue(field, 'record', { given: false })},`).join('\n');
  return `//! ${feature.words} on two devices, with a real server and a real broker.

mod common;

use common::*;
use foundation_proto::${name}::*;
use foundation_test_support::{Person${rows.length ? ', TestApp' : ''}};
use uuid::Uuid;
${rowHelpers(feature)}
async fn all(device: &Device) -> Vec<${item}> {
    let request = List${service} {
        workspace_id: device.workspace_id.clone(),
        ..List${service}::default()
    };
    device.call::<${item}List>("${name}/List", request).await.unwrap().items
}

${rows.length ? 'async ' : ''}fn draft(${rows.length ? 'app: &TestApp, ' : ''}device: &Device) -> Create${item} {
    Create${item} {
        id: Uuid::now_v7().to_string(),
        workspace_id: device.workspace_id.clone(),
${draftValues(feature, 'device.workspace_id')}
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_written_offline_reaches_the_other_device() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let (phone, laptop) = (Device::of(&app, &ayu).await, Device::of(&app, &ayu).await);
    let request = draft(${rows.length ? '&app, ' : ''}&phone)${rows.length ? '.await' : ''};

    phone.offline().await;
    let record: ${item} = phone.call("${name}/Create", request).await.unwrap();
    let change = Update${item} {
        id: record.id.clone(),
        base_version: record.version,
${changed}
${optional.length ? '        clear: vec![],\n' : ''}    };
    let edited: ${item} = phone.call("${name}/Update", change).await.unwrap();
    let expected = ${item} {
        updated_at_ms: edited.updated_at_ms,
${seen}
        ..record.clone()
    };
    assert_eq!(edited, expected);
    assert_eq!(all(&phone).await, [edited]);
    assert!(all(&laptop).await.is_empty());

    phone.online().await;
    phone.settled().await;
    until("the laptop has it as well", async || all(&laptop).await.first().is_some_and(|other| other.version == 2)).await;
    let received = all(&laptop).await.remove(0);
    let expected = ${item} {
        version: 2,
        updated_at_ms: received.updated_at_ms,
        ..expected
    };
    assert_eq!(received, expected);

    let id = record.id.clone();
    laptop.call::<Deleted>("${name}/Delete", Delete${item} { id }).await.unwrap();
    until("it is gone from the phone", async || all(&phone).await.is_empty()).await;
    laptop.settled().await;

    laptop.offline().await;
    let id = record.id.clone();
    let restored: ${item} = laptop.call("${name}/Restore", Restore${item} { id }).await.unwrap();
    assert_eq!(all(&laptop).await, [restored]);
    laptop.online().await;
    until("undone on the phone as well", async || all(&phone).await.len() == 1).await;
    laptop.settled().await;
    assert!(phone.problems().await.is_empty() && laptop.problems().await.is_empty());
}
${optional.length ? `
#[tokio::test(flavor = "multi_thread")]
async fn optional_values_can_be_made_empty_offline() {
    let app = live().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let phone = Device::of(&app, &ayu).await;
    let request = draft(${rows.length ? '&app, ' : ''}&phone)${rows.length ? '.await' : ''};
    let record: ${item} = phone.call("${name}/Create", request).await.unwrap();
    phone.settled().await;

    phone.offline().await;
    let request = Update${item} {
        id: record.id.clone(),
        base_version: all(&phone).await[0].version,
        clear: vec![${optional.map((field) => `"${field.name}".into()`).join(', ')}],
        ..Update${item}::default()
    };
    let cleared: ${item} = phone.call("${name}/Update", request).await.unwrap();
${optional.map((field) => `    assert_eq!(cleared.${field.name}, None);`).join('\n')}
    phone.online().await;
    phone.settled().await;
    let expected = ${item} {
        version: 2,
        updated_at_ms: all(&phone).await[0].updated_at_ms,
        ..cleared
    };
    assert_eq!(all(&phone).await, [expected]);
}
` : ''}`;
}
