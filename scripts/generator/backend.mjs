// The table, the server's part and its tests.
import { draftValues, editValues, rowHelpers, secondValue, testUses } from './samples.mjs';

const isText = (field) => field.type === 'text';

/** Joins with commas, on lines that aren't too long. */
export function wrapped(parts, pad, width = 96) {
  const lines = [''];
  for (const part of parts) {
    const line = lines.at(-1);
    if (line && line.length + part.length + 2 > width) lines.push(part);
    else lines[lines.length - 1] = line ? `${line}, ${part}` : part;
  }
  return lines.join(`,\n${pad}`);
}

const SQL = {
  text: 'text', int: 'bigint', money: 'bigint', bool: 'boolean', date: 'date', datetime: 'timestamptz', enum: 'integer', ref: 'uuid',
};

export function migration({ name, fields }) {
  const columns = fields.map((field) => {
    const refers = field.type === 'ref' ? ` REFERENCES ${field.target}` : '';
    const line = `    ${field.column} ${SQL[field.type]}${field.optional ? '' : ' NOT NULL'}${refers},`;
    if (field.type !== 'enum') return line;
    return `    -- ${field.options.map((option, at) => `${at + 1} ${option}`).join(', ')}\n${line}`;
  });
  const erased = fields.some(isText) ? ' Its text is erased\n-- after 30 days.' : '';
  return `-- What is deleted keeps its row, so nothing can bring it back by accident.${erased}
CREATE TABLE ${name} (
    id uuid PRIMARY KEY,
    workspace_id uuid NOT NULL REFERENCES workspaces ON DELETE CASCADE,
${columns.join('\n')}
    version bigint NOT NULL DEFAULT 1,
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz
);

CREATE INDEX ${name}_workspace ON ${name} (workspace_id, id DESC) WHERE deleted_at IS NULL;
`;
}

export const cargo = ({ kebab }) => `[package]
name = "foundation-${kebab}"
version.workspace = true
edition.workspace = true
rust-version.workspace = true
publish.workspace = true

[lints]
workspace = true

[dependencies]
foundation-auth.workspace = true
foundation-core.workspace = true
foundation-proto.workspace = true
async-trait.workspace = true
sqlx.workspace = true
uuid.workspace = true

[dev-dependencies]
foundation-test-support.workspace = true
prost.workspace = true
tokio.workspace = true
`;

export const lib = ({ name, service, words, fields }) => `//! ${words}.
//!
//! \`service.rs\` holds the rules, \`repo.rs\` the SQL.

mod repo;
mod service;

use async_trait::async_trait;
use foundation_core::{AppError, Feature, RequestContext};
use foundation_proto::${name}::${service}Handler;

pub use service::${service};

#[async_trait]
impl Feature for ${service} {
    fn name(&self) -> &'static str {
        service::FEATURE
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }
${fields.some(isText) ? `
    async fn clean_up(&self) -> Result<(), AppError> {
        self.erase_deleted().await
    }
` : ''}}
`;

const RUST = {
  text: 'String', int: 'i64', money: 'i64', bool: 'bool', date: 'String', datetime: 'i64', enum: 'i32', ref: 'Uuid',
};
const maybe = (type, optional) => (optional ? `Option<${type}>` : type);

/** How a value is read from its column, under the name the messages use. */
function readColumn({ type, column, name }) {
  if (type === 'date') return `to_char(${column}, 'YYYY-MM-DD') AS ${name}`;
  if (type === 'datetime') return `(extract(epoch FROM ${column}) * 1000)::bigint AS ${name}`;
  return column;
}

function writeColumn({ type }, place) {
  if (type === 'date') return `${place}::text::date`;
  if (type === 'datetime') return `to_timestamp(${place}::bigint / 1000.0)`;
  return place;
}

const binds = (from, fields) => fields.map((field) => {
  const borrowed = RUST[field.type] === 'String' ? '&' : '';
  return `        .bind(${borrowed}${from}.${field.name})`;
}).join('\n');

export function repo({ name, fields }) {
  const texts = fields.filter(isText);
  const refs = fields.filter((field) => field.type === 'ref');
  const clearable = fields.some((field) => field.optional);
  const names = `$${fields.length + 2}`;
  const sets = fields.map((field, at) => {
    const given = `coalesce(${writeColumn(field, `$${at + 2}`)}, ${field.column})`;
    return `${field.column} = ${field.optional ? `CASE WHEN '${field.name}' = ANY(${names}) THEN NULL ELSE ${given} END` : given}`;
  });
  const found = texts.map((field) => `strpos(lower(${field.column}), lower($4)) > 0`);
  const erasing = texts.map((field) => `${field.column} = ${field.optional ? 'NULL' : "''"}`);
  const unerased = texts.map((field) => (field.optional ? `${field.column} IS NOT NULL` : `${field.column} <> ''`));

  return `use foundation_core::AppError;
use sqlx::{AssertSqlSafe, FromRow, PgExecutor};
use uuid::Uuid;

#[derive(FromRow)]
pub struct Row {
    pub id: Uuid,
    pub workspace_id: Uuid,
${fields.map((field) => `    pub ${field.name}: ${maybe(RUST[field.type], field.optional)},`).join('\n')}
    pub version: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    /// Deleted so long ago that it can't come back.
    pub erased: bool,
}

/// What people fill in.
pub struct Values {
${fields.map((field) => `    pub ${field.name}: ${maybe(RUST[field.type], field.optional)},`).join('\n')}
}

/// Only what is given changes.
pub struct Edit {
${fields.map((field) => `    pub ${field.name}: ${maybe(RUST[field.type], true)},`).join('\n')}
${clearable ? '    /// The names of values to make empty.\n    pub clear: Vec<String>,\n' : ''}}

const COLUMNS: &str = "${wrapped(['id', 'workspace_id', ...fields.map(readColumn), 'version'], '    ')},
    (extract(epoch FROM updated_at) * 1000)::bigint AS updated_at_ms,
    deleted_at IS NOT NULL AS deleted,
    coalesce(deleted_at < now() - interval '30 days', false) AS erased";

fn returning(statement: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("{statement} RETURNING {COLUMNS}"))
}

fn select(condition: &'static str) -> AssertSqlSafe<String> {
    AssertSqlSafe(format!("SELECT {COLUMNS} FROM ${name} WHERE {condition}"))
}

/// \`None\` when the id is in use already.
pub async fn insert(
    db: impl PgExecutor<'_>,
    id: Uuid,
    workspace_id: Uuid,
    values: &Values,
) -> Result<Option<Row>, AppError> {
    let statement = returning(
        "INSERT INTO ${name} (${wrapped(['id', 'workspace_id', ...fields.map((field) => field.column)], '            ', 70)})
         VALUES (${wrapped(['$1', '$2', ...fields.map((field, at) => writeColumn(field, `$${at + 3}`))], '            ')})
         ON CONFLICT DO NOTHING",
    );
    Ok(sqlx::query_as(statement)
        .bind(id)
        .bind(workspace_id)
${binds('values', fields)}
        .fetch_optional(db)
        .await?)
}

/// Also finds deleted ones. Others can't change it until the transaction ends.
pub async fn lock(db: impl PgExecutor<'_>, id: Uuid) -> Result<Row, AppError> {
    let row = sqlx::query_as(select("id = $1 FOR UPDATE"))
        .bind(id)
        .fetch_optional(db)
        .await?;
    row.ok_or(AppError::NotFound)
}

pub async fn update(db: impl PgExecutor<'_>, id: Uuid, edit: &Edit) -> Result<Row, AppError> {
    let statement = returning(
        "UPDATE ${name} SET
            ${sets.join(',\n            ')},
            version = version + 1, updated_at = now()
         WHERE id = $1",
    );
    Ok(sqlx::query_as(statement)
        .bind(id)
${binds('edit', fields)}
${clearable ? '        .bind(&edit.clear)\n' : ''}        .fetch_one(db)
        .await?)
}

pub async fn set_deleted(db: impl PgExecutor<'_>, id: Uuid, deleted: bool) -> Result<Row, AppError> {
    let statement = returning(
        "UPDATE ${name} SET deleted_at = CASE WHEN $2 THEN now() END, version = version + 1, updated_at = now()
         WHERE id = $1",
    );
    Ok(sqlx::query_as(statement).bind(id).bind(deleted).fetch_one(db).await?)
}

pub async fn get(db: impl PgExecutor<'_>, workspace_id: Uuid, ids: &[Uuid]) -> Result<Vec<Row>, AppError> {
    let query = sqlx::query_as(select("workspace_id = $1 AND id = ANY($2) AND deleted_at IS NULL"));
    Ok(query.bind(workspace_id).bind(ids).fetch_all(db).await?)
}

/// Newest first, since ids start with the time they were made.
pub async fn list(
    db: impl PgExecutor<'_>,
    workspace_id: Uuid,
    after: Option<Uuid>,
    limit: i64,
${texts.length ? '    search: Option<&str>,\n' : ''}) -> Result<Vec<Row>, AppError> {
    let query = sqlx::query_as(select(
        "workspace_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id < $2)
${texts.length ? `         AND ($4::text IS NULL OR ${found.join('\n            OR ')})\n` : ''}         ORDER BY id DESC LIMIT $3",
    ));
    Ok(query
        .bind(workspace_id)
        .bind(after)
        .bind(limit)
${texts.length ? '        .bind(search)\n' : ''}        .fetch_all(db)
        .await?)
}
${refs.map((field) => `
/// Also when it was deleted, so that what refers to it can still be written.
pub async fn has_${field.name}(db: impl PgExecutor<'_>, workspace_id: Uuid, id: Uuid) -> Result<bool, AppError> {
    let query = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ${field.target} WHERE id = $1 AND workspace_id = $2)");
    Ok(query.bind(id).bind(workspace_id).fetch_one(db).await?)
}
`).join('')}${texts.length ? `
pub async fn erase_deleted(db: impl PgExecutor<'_>) -> Result<(), AppError> {
    sqlx::query(
        "UPDATE ${name} SET ${wrapped(erasing, '            ')}
         WHERE deleted_at < now() - interval '30 days' AND (${unerased.join('\n            OR ')})",
    )
    .execute(db)
    .await?;
    Ok(())
}
` : ''}`;
}

/** The check of a value that is there, or null when anything goes. */
export function check(field, value, { optional = field.optional } = {}) {
  const { type, name, kind } = field;
  if (type === 'text') return `checks::${optional ? 'long_text' : 'text'}("${name}", ${value}, LONGEST_TEXT)`;
  if (type === 'date') return `checks::date("${name}", ${value})`;
  if (type === 'datetime') return `checks::time("${name}", ${value})`;
  if (type === 'enum') return `checks::choice::<${kind}>("${name}", ${value})`;
  if (type === 'ref') return `checks::id("${name}", ${value})`;
  return null;
}

export const isString = ({ type }) => type === 'text' || type === 'date' || type === 'ref';

/** Reads a value from \`request\` and checks it, giving a \`Result\` no more. */
export function checked(field, { given = field.optional } = {}) {
  const from = `request.${field.name}`;
  if (!check(field, '')) return from;
  if (!given) return `${check(field, isString(field) ? `&${from}` : from)}?`;
  return `${from}${isString(field) ? '.as_deref()' : ''}.map(|value| ${check(field, 'value')}).transpose()?`;
}

export function service({ name, item, service, fields }) {
  const texts = fields.some(isText);
  const refs = fields.filter((field) => field.type === 'ref');
  const optional = fields.filter((field) => field.optional);
  const lines = (each, pad = '        ') => fields.map((field) => `${pad}${field.name}: ${each(field)},`).join('\n');
  const message = (field) => {
    if (field.type !== 'ref') return `row.${field.name}`;
    return field.optional ? `row.${field.name}.map(|id| id.to_string())` : `row.${field.name}.to_string()`;
  };

  return `use foundation_auth::{Role, require_member};
use foundation_core::changes::{self, Change};
use foundation_core::{AppError, RequestContext, ${fields.some((field) => check(field, '')) || optional.length ? 'checks, ' : ''}once, parse_id};
use foundation_proto::${name}::*;
use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::repo::{self, Edit, Row, Values};

pub const FEATURE: &str = "${name}";

${texts ? 'const LONGEST_TEXT: usize = 2_000;\n' : ''}const PAGE: usize = 200;

pub struct ${service} {
    db: PgPool,
}

fn message(row: Row) -> ${item} {
    ${item} {
        id: row.id.to_string(),
        workspace_id: row.workspace_id.to_string(),
        version: row.version,
        updated_at_ms: row.updated_at_ms,
${lines(message)}
    }
}

fn values(request: &Create${item}) -> Result<Values, AppError> {
    Ok(Values {
${lines((field) => checked(field))}
    })
}

fn edit(request: &Update${item}) -> Result<Edit, AppError> {
${optional.length ? `    checks::cleared(&request.clear, &[${optional.map((field) => `"${field.name}"`).join(', ')}])?;\n` : ''}    Ok(Edit {
${lines((field) => checked(field, { given: true }))}
${optional.length ? '        clear: request.clear.clone(),\n' : ''}    })
}
${refs.length ? `
/// Nothing of another workspace can be referred to.
async fn check_refs(tx: &mut PgConnection, workspace_id: Uuid, ${refs.map((field) => `${field.name}: Option<Uuid>`).join(', ')}) -> Result<(), AppError> {
${refs.map((field) => `    if let Some(id) = ${field.name}
        && !repo::has_${field.name}(&mut *tx, workspace_id, id).await?
    {
        return Err(AppError::invalid("invalid", "${field.name}"));
    }`).join('\n')}
    Ok(())
}
` : ''}
async fn record(tx: &mut PgConnection, row: &Row) -> Result<(), AppError> {
    let change = Change {
        workspace_id: row.workspace_id,
        feature: FEATURE,
        entity_id: row.id,
        version: row.version,
        deleted: row.deleted,
    };
    changes::record(tx, change).await
}

/// One this person may change. To anyone else it doesn't exist.
async fn find_mine(tx: &mut PgConnection, me: Uuid, id: &str) -> Result<Row, AppError> {
    let row = repo::lock(&mut *tx, parse_id(id)?).await?;
    require_member(tx, me, row.workspace_id, Role::Member).await?;
    Ok(row)
}

impl ${service} {
    pub fn new(db: PgPool) -> Self {
        Self { db }
    }
${texts ? `
    pub(crate) async fn erase_deleted(&self) -> Result<(), AppError> {
        repo::erase_deleted(&self.db).await
    }
` : ''}}

impl ${service}Handler for ${service} {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: Create${item}) -> Result<${item}, AppError> {
        let me = ctx.user()?.user_id;
        let id: Uuid = request.id.parse().map_err(|_| AppError::invalid("invalid_id", "id"))?;
        let workspace_id = parse_id(&request.workspace_id)?;
        let values = values(&request)?;
        once(&self.db, ctx, async |tx| {
            require_member(&mut *tx, me, workspace_id, Role::Member).await?;
${refs.length ? `            check_refs(tx, workspace_id, ${refs.map((field) => (field.optional ? `values.${field.name}` : `Some(values.${field.name})`)).join(', ')}).await?;\n` : ''}            if let Some(row) = repo::insert(&mut *tx, id, workspace_id, &values).await? {
                record(tx, &row).await?;
                return Ok(message(row));
            }
            // A very late repeat, unless the id belongs to something else.
            match find_mine(tx, me, &request.id).await {
                Ok(row) if row.workspace_id != workspace_id => Err(AppError::Conflict("id_taken")),
                Ok(row) if row.deleted => Err(AppError::Conflict("deleted")),
                Ok(row) => Ok(message(row)),
                Err(AppError::NotFound) => Err(AppError::Conflict("id_taken")),
                Err(error) => Err(error),
            }
        })
        .await
    }

    async fn update(&self, ctx: &RequestContext, request: Update${item}) -> Result<${item}, AppError> {
        let me = ctx.user()?.user_id;
        let edit = edit(&request)?;
        once(&self.db, ctx, async |tx| {
            let current = find_mine(tx, me, &request.id).await?;
            if current.deleted {
                return Err(AppError::Conflict("deleted"));
            }
            if current.version != request.base_version {
                return Err(AppError::Conflict("version_conflict"));
            }
${refs.length ? `            check_refs(tx, current.workspace_id, ${refs.map((field) => `edit.${field.name}`).join(', ')}).await?;\n` : ''}            let row = repo::update(&mut *tx, current.id, &edit).await?;
            record(tx, &row).await?;
            Ok(message(row))
        })
        .await
    }

    async fn delete(&self, ctx: &RequestContext, request: Delete${item}) -> Result<Deleted, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if !row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, true).await?;
                record(tx, &row).await?;
            }
            Ok(Deleted {
                id: row.id.to_string(),
                version: row.version,
            })
        })
        .await
    }

    async fn restore(&self, ctx: &RequestContext, request: Restore${item}) -> Result<${item}, AppError> {
        let me = ctx.user()?.user_id;
        once(&self.db, ctx, async |tx| {
            let mut row = find_mine(tx, me, &request.id).await?;
            if row.erased {
                return Err(AppError::Conflict("deleted"));
            }
            if row.deleted {
                row = repo::set_deleted(&mut *tx, row.id, false).await?;
                record(tx, &row).await?;
            }
            Ok(message(row))
        })
        .await
    }

    async fn get(&self, ctx: &RequestContext, request: Get${service}) -> Result<${item}List, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_member(&self.db, me, workspace_id, Role::Member).await?;
        if request.ids.len() > PAGE {
            return Err(AppError::invalid("too_many", "ids"));
        }
        let ids: Vec<Uuid> = request.ids.iter().filter_map(|id| id.parse().ok()).collect();
        let rows = repo::get(&self.db, workspace_id, &ids).await?;
        Ok(${item}List {
            items: rows.into_iter().map(message).collect(),
            more: false,
        })
    }

    async fn list(&self, ctx: &RequestContext, request: List${service}) -> Result<${item}List, AppError> {
        let (me, workspace_id) = (ctx.user()?.user_id, parse_id(&request.workspace_id)?);
        require_member(&self.db, me, workspace_id, Role::Member).await?;
        let after = request.after_id.as_deref().map(parse_id).transpose()?;
${texts ? '        let search = request.search.as_deref().map(str::trim).filter(|search| !search.is_empty());\n' : ''}        // One more than a page, to know whether another follows.
        let mut rows = repo::list(&self.db, workspace_id, after, PAGE as i64 + 1${texts ? ', search' : ''}).await?;
        let more = rows.len() > PAGE;
        rows.truncate(PAGE);
        Ok(${item}List {
            items: rows.into_iter().map(message).collect(),
            more,
        })
    }
}
`;
}

export function tests(feature) {
  const { name, item, service, fields } = feature;
  const texts = fields.filter(isText);
  const optional = fields.filter((field) => field.optional);
  const others = optional.length ? '        clear: vec![],\n' : '';
  const [first] = [...fields.filter((field) => field.type !== 'ref'), ...fields];
  const lines = (from, pad) => fields.map((field) => `${pad}${field.name}: ${from}.${field.name}${isString(field) ? '.clone()' : ''},`).join('\n');
  const wrong = fields.flatMap((field) => {
    const cases = {
      text: [...(field.optional ? [] : [['" ".into()', 'required']]), ['"a".repeat(2_001)', 'too_long']],
      date: [['"2026-02-30".into()', 'invalid']],
      datetime: [['i64::MAX', 'invalid']],
      enum: [['0', 'required'], ['99', 'invalid']],
      ref: [['Uuid::now_v7().to_string()', 'invalid']],
    }[field.type] ?? [];
    return cases.map(([value, key]) => ({ field, key, value: field.optional ? `Some(${value})` : value }));
  });

  return `${testUses(feature)}
async fn write<Request: Message, Answer: Message + Default>(
    app: &TestApp,
    who: &Person,
    method: &str,
    request: Request,
) -> Result<Answer, String> {
    app.command(&format!("${name}/{method}"), &who.access_token, Uuid::now_v7(), &request)
        .await
}
${rowHelpers(feature)}
${needsApp(feature) ? 'async ' : ''}fn draft(${draftUses(feature)}who: &Person) -> Create${item} {
    Create${item} {
        id: Uuid::now_v7().to_string(),
        workspace_id: who.workspace_id.clone(),
${draftValues(feature, 'who.workspace_id')}
    }
}

async fn create(app: &TestApp, who: &Person) -> ${item} {
    write(app, who, "Create", draft(${draftGives(feature)}who)${waits(feature)}).await.unwrap()
}

fn edit(record: &${item}, base_version: i64) -> Update${item} {
    Update${item} {
        id: record.id.clone(),
        base_version,
        ${first.name}: ${secondValue(first, 'record')},
${fields.length > 1 || optional.length ? `        ..Update${item}::default()\n` : ''}    }
}

async fn delete(app: &TestApp, who: &Person, record: &${item}) -> Result<Deleted, String> {
    write(app, who, "Delete", Delete${item} { id: record.id.clone() }).await
}

async fn list(app: &TestApp, who: &Person, workspace_id: &str) -> Result<Vec<${item}>, String> {
    let request = List${service} {
        workspace_id: workspace_id.into(),
        ..List${service}::default()
    };
    let list: ${item}List = app.call("${name}/List", Some(&who.access_token), &request).await?;
    Ok(list.items)
}

async fn changes(app: &TestApp, who: &Person) -> ChangeList {
    let request = ChangesRequest {
        workspace_id: who.workspace_id.clone(),
        after_seq: 0,
    };
    app.call("realtime/Changes", Some(&who.access_token), &request)
        .await
        .unwrap()
}

#[tokio::test]
async fn what_is_written_can_be_read_and_changed() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let request = draft(${draftGives(feature, '&app')}&ayu)${waits(feature)};
    let record: ${item} = write(&app, &ayu, "Create", request.clone()).await.unwrap();
    let expected = ${item} {
        id: request.id.clone(),
        workspace_id: request.workspace_id.clone(),
        version: 1,
        updated_at_ms: record.updated_at_ms,
${lines('request', '        ')}
    };
    assert_eq!(record, expected);

    let request = Update${item} {
        id: record.id.clone(),
        base_version: 1,
${editValues(feature)}
${others}    };
    let changed: ${item} = write(&app, &ayu, "Update", request).await.unwrap();
    let expected = ${item} {
        version: 2,
        updated_at_ms: changed.updated_at_ms,
${editValues(feature, { given: false })}
        ..record.clone()
    };
    assert_eq!(changed, expected);
    assert!(changed.updated_at_ms >= record.updated_at_ms);
    assert_eq!(list(&app, &ayu, &ayu.workspace_id).await.unwrap(), [changed]);

    let log = changes(&app, &ayu).await;
    let seen: Vec<_> = log
        .items
        .iter()
        .map(|change| (change.feature.as_str(), change.operation(), change.version))
        .collect();
    assert_eq!(seen, [("${name}", Operation::Saved, 1), ("${name}", Operation::Saved, 2)]);
}
${optional.length ? `
#[tokio::test]
async fn optional_values_can_be_left_out_and_made_empty() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let request = Create${item} {
${optional.map((field) => `        ${field.name}: None,`).join('\n')}
${optional.length < fields.length ? '' : `        id: Uuid::now_v7().to_string(),\n        workspace_id: ayu.workspace_id.clone(),\n`}${optional.length < fields.length ? `        ..draft(${draftGives(feature, '&app')}&ayu)${waits(feature)}\n` : ''}    };
    let empty: ${item} = write(&app, &ayu, "Create", request).await.unwrap();
${optional.map((field) => `    assert_eq!(empty.${field.name}, None);`).join('\n')}

    let full = create(&app, &ayu).await;
    let clear = |names: &[&str]| Update${item} {
        id: full.id.clone(),
        base_version: 1,
        clear: names.iter().map(|name| name.to_string()).collect(),
        ..Update${item}::default()
    };
    let refused = write::<_, ${item}>(&app, &ayu, "Update", clear(&["id"])).await;
    assert_eq!(refused.unwrap_err(), "invalid");
    let request = clear(&[${optional.map((field) => `"${field.name}"`).join(', ')}]);
    let cleared: ${item} = write(&app, &ayu, "Update", request).await.unwrap();
    let expected = ${item} {
        version: 2,
        updated_at_ms: cleared.updated_at_ms,
${optional.map((field) => `        ${field.name}: None,`).join('\n')}
        ..full
    };
    assert_eq!(cleared, expected);
}
` : ''}${wrong.length ? `
#[tokio::test]
async fn wrong_values_are_refused() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let right = draft(${draftGives(feature, '&app')}&ayu)${waits(feature)};
    let wrong = [
${wrong.map(({ field, value, key }) => `        ("${key}", Create${item} { ${field.name}: ${value}, ..right.clone() }),`).join('\n')}
    ];
    for (key, request) in wrong {
        let refused = write::<_, ${item}>(&app, &ayu, "Create", request.clone()).await;
        assert_eq!(refused.unwrap_err(), key, "{request:?}");
    }
    assert!(list(&app, &ayu, &ayu.workspace_id).await.unwrap().is_empty());
}
` : ''}
#[tokio::test]
async fn an_edit_of_an_old_version_is_refused() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let record = create(&app, &ayu).await;
    let (first, second) = tokio::join!(
        write::<_, ${item}>(&app, &ayu, "Update", edit(&record, 1)),
        write::<_, ${item}>(&app, &ayu, "Update", edit(&record, 1)),
    );
    assert_eq!([&first, &second].iter().filter(|answer| answer.is_ok()).count(), 1);
    assert_eq!(first.and(second).unwrap_err(), "version_conflict");
}

#[tokio::test]
async fn deleting_can_be_repeated_and_undone_but_not_by_accident() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let request = draft(${draftGives(feature, '&app')}&ayu)${waits(feature)};
    let record: ${item} = write(&app, &ayu, "Create", request.clone()).await.unwrap();
    for _ in 0..2 {
        assert_eq!(delete(&app, &ayu, &record).await.unwrap().version, 2);
    }
    assert!(list(&app, &ayu, &ayu.workspace_id).await.unwrap().is_empty());

    // An edit from a device that was offline, and a very late repeat of the create.
    let edited = write::<_, ${item}>(&app, &ayu, "Update", edit(&record, 1)).await;
    assert_eq!(edited.unwrap_err(), "deleted");
    let repeated = write::<_, ${item}>(&app, &ayu, "Create", request).await;
    assert_eq!(repeated.unwrap_err(), "deleted");

    let id = record.id.clone();
    let restored: ${item} = write(&app, &ayu, "Restore", Restore${item} { id }).await.unwrap();
    let expected = ${item} {
        version: 3,
        updated_at_ms: restored.updated_at_ms,
        ..record
    };
    assert_eq!(restored, expected);
}

#[tokio::test]
async fn after_thirty_days_it_stays_deleted() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let record = create(&app, &ayu).await;
    delete(&app, &ayu, &record).await.unwrap();
    app.execute("UPDATE ${name} SET deleted_at = now() - interval '31 days'").await;
    app.clean_up().await;
    let id = record.id.clone();
    let restored = write::<_, ${item}>(&app, &ayu, "Restore", Restore${item} { id }).await;
    assert_eq!(restored.unwrap_err(), "deleted");
${texts.length ? `    let stored: String = sqlx::query_scalar("SELECT stored::text FROM ${name} stored")
        .fetch_one(&app.db)
        .await
        .unwrap();
    assert!(!stored.contains("First"), "{stored}");
` : ''}}

#[tokio::test]
async fn outsiders_get_nowhere() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    let eve = Person::sign_up(&app, "eve@example.com").await;
    let record = create(&app, &ayu).await;
    let id = record.id.clone();
    let answers = [
        list(&app, &eve, &ayu.workspace_id).await.unwrap_err(),
        write::<_, ${item}>(&app, &eve, "Create", draft(${draftGives(feature, '&app')}&ayu)${waits(feature)})
            .await
            .unwrap_err(),
        write::<_, ${item}>(&app, &eve, "Update", edit(&record, 1)).await.unwrap_err(),
        delete(&app, &eve, &record).await.unwrap_err(),
        write::<_, ${item}>(&app, &eve, "Restore", Restore${item} { id }).await.unwrap_err(),
    ];
    assert!(answers.iter().all(|key| key == "not_found"), "{answers:?}");
    // Reading by id from their own workspace doesn't show it either.
    let request = Get${service} {
        workspace_id: eve.workspace_id.clone(),
        ids: vec![record.id.clone()],
    };
    let found: ${item}List = app.call("${name}/Get", Some(&eve.access_token), &request).await.unwrap();
    assert!(found.items.is_empty());
}
${texts.length ? `
#[tokio::test]
async fn searching_finds_part_of_the_text() {
    let app = app().await;
    let ayu = Person::sign_up(&app, "ayu@example.com").await;
    create(&app, &ayu).await;
    for (search, count) in [("IRS", 1), (" ", 1), ("%", 0)] {
        let request = List${service} {
            workspace_id: ayu.workspace_id.clone(),
            search: Some(search.into()),
            after_id: None,
        };
        let found: ${item}List = app.call("${name}/List", Some(&ayu.access_token), &request).await.unwrap();
        assert_eq!(found.items.len(), count, "{search}");
    }
}
` : ''}`;
}

const needsApp = ({ rows }) => rows.length > 0;
const waits = (feature) => (needsApp(feature) ? '.await' : '');
const draftUses = (feature) => (needsApp(feature) ? 'app: &TestApp, ' : '');
const draftGives = (feature, app = 'app') => (needsApp(feature) ? `${app}, ` : '');
