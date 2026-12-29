// Values for the tests of a feature, and rows of other features that it refers to.
import { pascal, Stop } from '../names.mjs';

const FIRST = {
  text: '"First".into()',
  int: '3',
  money: '12_500',
  bool: 'true',
  date: '"2026-12-31".into()',
  datetime: '1_798_700_400_123',
};
const SECOND = {
  text: '"Second".into()',
  int: '4',
  money: '9_900',
  bool: 'false',
  date: '"2027-02-28".into()',
  datetime: '-86_400_001',
};

const option = ({ kind, options }, at) => `${kind}::${pascal(options[Math.min(at, options.length - 1)])}.into()`;

/** Every value filled in, except a reference to one of its own kind: there is none yet. */
export function draftValues({ name, fields }, workspace) {
  return fields.map((field) => {
    const own = field.type === 'ref' && field.target === name;
    let value = FIRST[field.type];
    if (field.type === 'enum') value = option(field, 0);
    if (field.type === 'ref') value = `add_to_${field.target}(app, &${workspace}).await`;
    return `        ${field.name}: ${own ? 'None' : field.optional ? `Some(${value})` : value},`;
  }).join('\n');
}

/** Another value for an edit. A reference stays, since finding another is more than a test needs. */
export function secondValue(field, record, { given = true } = {}) {
  if (field.type === 'ref') {
    const same = `${record}.${field.name}.clone()`;
    return field.optional || !given ? same : `Some(${same})`;
  }
  const value = field.type === 'enum' ? option(field, 1) : SECOND[field.type];
  return given || field.optional ? `Some(${value})` : value;
}

export const editValues = ({ fields }, options) =>
  fields.map((field) => `        ${field.name}: ${secondValue(field, 'record', options)},`).join('\n');

export const testUses = ({ name }) => `use foundation_proto::${name}::*;
use foundation_proto::realtime::{ChangeList, ChangesRequest, Operation};
use foundation_test_support::{Person, TestApp, app};
use prost::Message;
use uuid::Uuid;
`;

/** The columns of a table that a row can't do without, or null when there is no such table. */
export function neededColumns(migrations, table) {
  const body = migrations.match(new RegExp(`CREATE TABLE (?:IF NOT EXISTS )?${table} \\(\\n([\\s\\S]*?)\\n\\);`))?.[1];
  if (body === undefined) return null;
  return body.split('\n').map((line) => line.replace(/--.*/, '').trim()).filter(Boolean)
    .map((line) => line.match(/^([a-z_][a-z0-9_]*) (\w+)(.*)$/)).filter(Boolean)
    .map(([, column, type, more]) => ({
      column, type, needed: /NOT NULL/.test(more) && !/DEFAULT/.test(more), refers: more.match(/REFERENCES (\w+)/)?.[1],
    }));
}

const VALUES = {
  text: "'x'", boolean: 'false', date: "'2026-12-31'", timestamptz: 'now()', uuid: 'gen_random_uuid()',
};

/** Every table a test has to add a row to, the ones they refer to included. */
export function rowsFor(migrations, own, targets) {
  const rows = new Map();
  const add = (table) => {
    if (table === own || rows.has(table)) return;
    const columns = neededColumns(migrations, table);
    if (!columns) throw new Stop(`There is no table called ${table} in backend/migrations. Create that feature first.`);
    if (!columns.some(({ column }) => column === 'workspace_id')) {
      throw new Stop(`${table} doesn't belong to a workspace, so it can't be referred to with ref(${table}).`);
    }
    const needed = columns.filter(({ column, needed }) => needed && column !== 'workspace_id' && column !== 'id');
    rows.set(table, needed);
    for (const { refers } of needed) if (refers) add(refers);
  };
  targets.forEach(add);
  return [...rows].map(([table, columns]) => ({ table, columns }));
}

export function rowHelpers({ rows }) {
  return rows.map(({ table, columns }) => {
    const refers = columns.filter((column) => column.refers);
    const names = ['id', 'workspace_id', ...columns.map(({ column }) => column)];
    const values = ["'{id}'", "'{workspace_id}'", ...columns.map(({ column, type, refers }) => (refers ? `'{${column}}'` : VALUES[type] ?? '1'))];
    return `
/// Something to refer to.
async fn add_to_${table}(app: &TestApp, workspace_id: &str) -> String {
    let id = Uuid::now_v7().to_string();
${refers.map(({ column, refers }) => `    let ${column} = add_to_${refers}(app, workspace_id).await;\n`).join('')}    app.execute(&format!(
        "INSERT INTO ${table} (${names.join(', ')})
         VALUES (${values.join(', ')})"
    ))
    .await;
    id
}
`;
  }).join('');
}
