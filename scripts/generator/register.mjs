// The one line a feature adds to each list. Every edit gives the new text, or null when the list isn't recognised.

const indent = (line) => line.match(/^\s*/)[0];

/** Among the first lines in a row that match, in alphabetical order. */
const among = (block, line) => (text) => {
  const lines = text.split('\n');
  const start = lines.findIndex((other) => block.test(other));
  if (start < 0) return null;
  let end = start;
  while (end < lines.length && block.test(lines[end])) end++;
  const later = lines.slice(start, end).findIndex((other) => other.trim() > line);
  lines.splice(later < 0 ? end : start + later, 0, indent(lines[start]) + line);
  return lines.join('\n');
};

/** Above the first line that matches. */
const above = (mark, added) => (text) => {
  const lines = text.split('\n');
  const at = lines.findIndex((line) => mark.test(line));
  if (at < 0) return null;
  lines.splice(at, 0, ...added.split('\n').map((line) => indent(lines[at]) + line));
  return lines.join('\n');
};

const edit = (path, line, change) => ({ path, line, change });

export function backendLines({ name, kebab, service, files }) {
  const dependency = /^foundation-/;
  const item = `Box::new(foundation_${name}::${service}::new(db.clone())),`;
  const inList = (text) => {
    const lines = text.split('\n');
    const start = lines.findIndex((line) => line.includes('let mut features'));
    const end = lines.findIndex((line, at) => at > start && /^\s*\];/.test(line));
    if (start < 0 || end < 0) return null;
    lines.splice(end, 0, `${indent(lines[end])}    ${item}`);
    return lines.join('\n');
  };
  const takesFiles = (text) => {
    const list = /(const WITH_FILES: &\[&str\] = &\[[^\]]*?)(,?\s*)\];/;
    return list.test(text) ? text.replace(list, `$1, "${name}"];`) : null;
  };
  const own = `foundation-${kebab} = { path = "features/${name}" }`;
  const used = `foundation-${kebab}.workspace = true`;
  return [
    edit('backend/Cargo.toml', own, among(dependency, own)),
    edit('backend/crates/server/Cargo.toml', used, among(dependency, used)),
    edit('backend/crates/server/src/lib.rs', item, inList),
    ...(files ? [edit('backend/crates/server/src/lib.rs', `"${name}" in WITH_FILES`, takesFiles)] : []),
  ];
}

export function sdkLines({ name, kebab, camel, service }) {
  const dependency = /^foundation-/;
  const own = `foundation-client-${kebab} = { path = "features/${name}" }`;
  const used = `foundation-client-${kebab}.workspace = true`;
  const item = `Box::new(foundation_client_${name}::${service})`;
  const inList = (text) => {
    const found = /(fn features\(\)[^{]*\{\s*vec!\[)([^\]]*)\]/;
    return found.test(text) ? text.replace(found, (_, start, list) => `${start}${[list.trim().replace(/,$/, ''), item].filter(Boolean).join(', ')}]`) : null;
  };
  const driver = 'apps/shared/driver/src/commonMain/kotlin/app/foundation/driver/Driver.kt';
  const brought = `import app.foundation.proto.${name}.${service}Client`;
  const client = `val ${camel} = ${service}Client(calls)`;
  return [
    edit('sdk/Cargo.toml', own, among(dependency, own)),
    edit('sdk/crates/sdk/Cargo.toml', used, among(dependency, used)),
    edit('sdk/crates/sdk/src/lib.rs', item, inList),
    edit(driver, brought, among(/^import /, brought)),
    edit(driver, client, among(/^ {4}val \w+ = \w+Client\(calls\)/, client)),
  ];
}

export function composeLines({ name, camel, service, words }) {
  const app = 'apps/shared/app/src/commonMain';
  const code = `${app}/kotlin/app/foundation/app`;
  const from = `import app.foundation.feature.${name}`;
  const lines = [
    ['apps/settings.gradle.kts', `":shared:feature:${name}",`, (line) => among(/^ {4}":shared:feature:/, line)],
    ['apps/shared/app/build.gradle.kts', `implementation(projects.shared.feature.${camel})`, (line) => among(/^\s+implementation\(projects\.shared\.feature\./, line)],
    [`${code}/Modules.kt`, `${from}.${camel}Module`, (line) => among(/^import /, line)],
    [`${code}/Modules.kt`, `${camel}Module(),`, (line) => among(/^\s+\w+Module\(\),/, line)],
    [`${code}/Places.kt`, `${from}.${camel}Places`, (line) => among(/^import /, line)],
    [`${code}/Places.kt`, `${camel}Places()`, (line) => among(/^\s+\w+Places\(\)/, line)],
    [`${code}/App.kt`, `${from}.${service}Place`, (line) => among(/^import /, line)],
    [`${code}/App.kt`, `${from}.${camel}Entries`, (line) => among(/^import /, line)],
    [`${code}/App.kt`, `Tab(${service}Place, stringResource(Res.string.${name}), Icons.Folder),`, (line) => above(/Tab\(SettingsPlace,/, line)],
    [`${code}/App.kt`, `${camel}Entries()`, (line) => above(/^\s+settingsEntries\(/, line)],
    [`${app}/composeResources/values/strings.xml`, `<string name="${name}">${words}</string>`, (line) => above(/<string name="settings">/, line)],
    [`${app}/composeResources/values-id/strings.xml`, `<string name="${name}">${words}</string>`, (line) => above(/<string name="settings">/, line)],
  ];
  return lines.map(([path, line, change]) => edit(path, line, change(line)));
}

export function webLines({ name, kebab, camel, service, words }) {
  const texts = (none, tooMany) => `${camel}: {\n\t${camel}: '${words}',\n\tnone: '${none}',\n\ttooMany: '${tooMany}',\n},`;
  const services = 'web/src/lib/api/services.ts';
  const brought = `import { ${service} } from '$proto/${name}_pb.ts';`;
  const client = `${camel}: writes(${service}),`;
  const english = texts(`No ${words.toLowerCase()} yet`, 'These are the newest 1,000.');
  const indonesian = texts('Belum ada isinya', 'Ini 1.000 yang terbaru.');
  const place = `{ href: '/${kebab}', text: i18n.words.${camel}.${camel}, icon: 'folder' as const, chosen: at.startsWith('/${kebab}') },`;
  return [
    edit(services, brought, among(/^import /, brought)),
    edit(services, client, among(/^\t\w+: writes\(/, client)),
    edit('web/src/lib/i18n/en.ts', english, above(/^\tsettings: \{/, english)),
    edit('web/src/lib/i18n/id.ts', indonesian, above(/^\tsettings: \{/, indonesian)),
    edit('web/src/routes/(app)/+layout.svelte', place, above(/\{ href: '\/settings'/, place)),
  ];
}
