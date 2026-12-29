// Reads --fields, such as `title:text, total:money, status:enum(new|paid), customer:ref(customers)?`.
import { isName, pascal, RESERVED, Stop } from '../names.mjs';

const TYPES = ['text', 'int', 'money', 'bool', 'date', 'datetime', 'enum', 'ref'];

/** Every record has these, or the code around them uses the word. */
const OWN = new Set('id workspace_id version base_version updated_at updated_at_ms deleted deleted_at erased clear'.split(' '));

/** Words SQL keeps for itself. */
export const SQL = new Set(
  ('all analyse analyze and any array asc asymmetric authorization binary both case cast check collate collation column ' +
    'concurrently constraint create cross current_catalog current_date current_role current_schema current_time ' +
    'current_timestamp current_user default deferrable desc distinct do else end except false fetch for foreign freeze ' +
    'from full grant group having ilike in initially inner intersect into is isnull join lateral leading left like limit ' +
    'localtime localtimestamp natural not notnull null offset on only or order outer overlaps placing primary references ' +
    'returning right select session_user similar some symmetric table tablesample then to trailing true union unique user ' +
    'using variadic verbose when where window with').split(' '),
);

const reserved = (name) => RESERVED.has(name) || SQL.has(name);

/**
 * `name` is what the messages call it, and `column` what the table does.
 *
 * @param {string} item What one record is called, such as `Order`.
 */
export function readFields(text, item) {
  const fields = text.split(',').map((part) => part.trim()).filter(Boolean).map((part) => readField(part, item));
  if (!fields.length) throw new Stop('Name at least one field. For example: --fields "title:text, paid:bool"');
  const seen = new Set();
  for (const { name, column } of fields) {
    for (const word of new Set([name, column])) {
      if (seen.has(word)) throw new Stop(`Two fields come out as ${word}. A name can't be used twice.`);
      seen.add(word);
    }
  }
  return fields;
}

function readField(text, item) {
  const [, written, type, , inside, mark] = text.match(/^([^\s:]+)\s*:\s*(\w+)(\(([^)]*)\))?\s*(\?)?$/) ?? [];
  if (!written) throw new Stop(`"${text}" isn't a field. Write a name and a type, such as title:text or note:text?`);
  if (type === 'file') throw new Stop(`Files aren't a field: they are attached to a record, up to 20 of them. Leave out ${written} and add --files.`);
  if (!TYPES.includes(type)) throw new Stop(`"${type}" isn't a type. Use one of: ${TYPES.join(', ')}.`);
  if (!isName(written)) throw new Stop(`"${written}" can't name a field. Use lowercase letters, with _ between words.`);
  const takes = type === 'enum' || type === 'ref';
  if (!takes && inside !== undefined) throw new Stop(`${type} takes nothing in brackets: ${written}:${type}`);

  const field = { name: written, column: written, type, optional: mark === '?' };
  if (type === 'datetime') {
    field.column = written.replace(/_ms$/, '');
    field.name = `${field.column}_ms`;
  }
  if (type === 'ref') {
    if (!isName(inside)) throw new Stop(`Say what ${written} refers to, such as ${written}:ref(customers)`);
    field.name = field.column = written.endsWith('_id') ? written : `${written}_id`;
    field.target = inside;
  }
  if (type === 'enum') Object.assign(field, readOptions(written, inside, item));
  for (const name of [field.name, field.column]) {
    if (OWN.has(name)) throw new Stop(`Every record has its own ${name} already. Choose another name.`);
    if (reserved(name)) throw new Stop(`"${name}" is a reserved word in SQL, Rust or Kotlin. Choose another name.`);
  }
  return field;
}

function readOptions(name, inside, item) {
  const options = (inside ?? '').split('|').map((option) => option.trim());
  if (!inside?.trim()) throw new Stop(`Name the options of ${name}, such as ${name}:enum(new|paid)`);
  for (const option of options) {
    if (!isName(option)) throw new Stop(`"${option}" can't be an option. Use lowercase letters, with _ between words.`);
    if (option === 'self' || option === 'unspecified') throw new Stop(`"${option}" is a reserved word. Choose another option.`);
  }
  if (new Set(options).size < options.length) throw new Stop(`${name} has the same option twice.`);
  if (name === 'list') throw new Stop(`"list" is a reserved word for an enum. Choose another name.`);
  const kind = `${item}${pascal(name)}`;
  return { options, kind, prefix: kind.replace(/([a-z0-9])([A-Z])/g, '$1_$2').toUpperCase() };
}
