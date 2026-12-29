// The messages of a feature.

const kinds = {
  text: () => 'string',
  int: () => 'int64',
  money: () => 'int64',
  bool: () => 'bool',
  date: () => 'string',
  datetime: () => 'int64',
  enum: (field) => field.kind,
  ref: () => 'string',
};
const notes = {
  money: 'In whole minor units, such as cents.',
  date: 'Such as 2026-12-31.',
};

export function protoFile({ name, item, service, fields }, languages) {
  const lines = (from, { optional = (field) => field.optional, explain = false } = {}) =>
    fields.map((field, at) => {
      const note = explain && notes[field.type] ? `  // ${notes[field.type]}\n` : '';
      return `${note}  ${optional(field) ? 'optional ' : ''}${kinds[field.type](field)} ${field.name} = ${from + at};`;
    }).join('\n');
  const clearable = fields.some((field) => field.optional);
  const searchable = fields.some((field) => field.type === 'text');
  const enums = fields.filter((field) => field.type === 'enum').map(({ kind, prefix, options }) => {
    const values = ['unspecified', ...options].map((option, at) => `  ${prefix}_${option.toUpperCase()} = ${at};`);
    return `enum ${kind} {\n${values.join('\n')}\n}\n\n`;
  });

  return `// generate: ${languages.join(', ') || 'rust'}
syntax = "proto3";

package foundation.${name}.v1;

option java_package = "app.foundation.proto.${name}";

${enums.join('')}message ${item} {
  string id = 1;
  string workspace_id = 2;
  int64 version = 3;
  int64 updated_at_ms = 4;
${lines(5, { explain: true })}
}

message Create${item} {
  // Made on the device, so what was written offline can be changed before it is sent.
  string id = 1;
  string workspace_id = 2;
${lines(3)}
}

// Only what is given changes.
message Update${item} {
  string id = 1;
  int64 base_version = 2;
${clearable ? `  // The names of optional values to make empty.
  repeated string clear = 3;
` : ''}${lines(clearable ? 4 : 3, { optional: () => true })}
}

message Delete${item} {
  string id = 1;
}

message Deleted {
  string id = 1;
  int64 version = 2;
}

// Works for 30 days after it was deleted.
message Restore${item} {
  string id = 1;
}

// What was deleted, or isn't in this workspace, is left out of the answer.
message Get${service} {
  string workspace_id = 1;
  repeated string ids = 2;
}

message List${service} {
  string workspace_id = 1;
  // The id of the last one received so far. Leave it out for the first page.
  optional string after_id = 2;
${searchable ? '  optional string search = 3;\n' : ''}}

message ${item}List {
  repeated ${item} items = 1;
  // There is another page.
  bool more = 2;
}

service ${service} {
  rpc Create(Create${item}) returns (${item});
  rpc Update(Update${item}) returns (${item});
  rpc Delete(Delete${item}) returns (Deleted);
  rpc Restore(Restore${item}) returns (${item});
  // Can be watched.
  rpc Get(Get${service}) returns (${item}List);
  // Can be watched.
  rpc List(List${service}) returns (${item}List);
}
`;
}
