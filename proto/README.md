# Schemas

One file per feature. You write messages and a `service`; the script writes the code for each language.

```bash
scripts/proto new orders
```

Creates a small `orders.proto` to edit. Or write the file yourself: the script only needs the `package` and `java_package` lines to follow the pattern in `notes.proto`.

```bash
scripts/proto gen orders
```

The first time, it asks which languages you want. Rust is always on. Use the arrows and space, then enter. The answer is kept in the first line of the file, `// generate: kotlin, typescript`, and used from then on. Change it there, with `--pick`, or with `--kotlin`, `--typescript`, `--all` or `--rust-only`. Without a name, `gen` does every file.

| You get | Where | Use |
|---|---|---|
| Rust | `gen/rust/src` | Implement `OrdersHandler`; `dispatch` runs a method by name |
| Kotlin | `gen/kotlin` | Call `OrdersClient(calls).create(id = …, title = …)` |
| Kotlin, for a read marked `// Can be watched.` | `gen/kotlin` | Collect `client.watchList(…)`: the answer now, and again whenever it changes |
| TypeScript | `gen/typescript` | `OrderSchema` and the `Orders` service, for `@bufbuild/protobuf` |

Commit the generated code, but don't edit it. Nothing else in the repo is ever touched.

```bash
scripts/proto check
```

CI runs this. It fails if you forgot to generate, or if a change would break an app that is already installed.

```bash
scripts/proto decode orders.Order message.bin
```

Prints a binary message as text. It also reads from a pipe.

## Rules worth knowing
- **Never reuse or renumber a field.** Add new ones with new numbers. To drop one, delete it and write `reserved 4;` in its place.
- **Mark a field `optional` if it can be missing.** In Kotlin, other text and number fields must be given; `bool` and lists have defaults.
- Removing a method or service breaks older apps, so `check` refuses it. If no installed app uses it, list the file under `ignore` in the `breaking` part of `buf.yaml`.
- **Write `// Can be watched.` right above the `rpc` of a read** that screens show. Leave it off anything that changes data.
- Streaming methods aren't supported. Live updates go through MQTT.
- 64-bit numbers arrive as `bigint` in TypeScript.

## What it needs
Node and Rust always, and Java 17 or newer for Kotlin. Other tools are fetched on first use. People who don't change schemas need none of them.
