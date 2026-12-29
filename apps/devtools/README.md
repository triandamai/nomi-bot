# DevTools

A library for looking inside an app while it runs: what it sends and receives, what it stores, and what happens when the server answers differently. It has its own theme, components, icons and texts, and knows nothing of the app it is in. No Material and no Koin.

## Adding it to an app
Wrap the whole app, sign-in included, and only in debug builds:

```kotlin
DevTools(connection, theme = DevToolsTheme.System, language = "en") { App() }
```

`DevToolsConnection` is all it needs from the app:

| Member | Gives |
|---|---|
| `device` | The name shown in Storage |
| `status` | Whether someone is signed in and online, and how much is unsent or refused |
| `preferences` | The small settings of the app. DevTools keeps its own places there, under `devtools_…` |
| `ask(method, request)` | Asks once. Throws if it can't be done |
| `watch(method)` | The answer now, and again whenever it is different |

In this repo that is [DevToolsEntry.kt](../shared/app/src/debugMain/kotlin/app/foundation/app/DevToolsEntry.kt), the only file that knows both sides. Release builds use an empty one and don't contain this library.

## What it asks
Requests and answers are JSON. In this repo the `devtools` feature of the Rust SDK answers them. The classes are in `DevToolsState.kt`.

| Method | Does |
|---|---|
| `ListHttp`, `ClearHttp` | Requests, and the records a sync brought |
| `ListRealtime`, `ClearRealtime` | Live messages, and how the connection is |
| `RetryRealtime` | Connects now instead of waiting |
| `ListTables`, `ReadTable`, `ClearTable`, `DeleteRow`, `RunSql` | The database on the device |
| `ListMocks`, `SaveMock`, `SetMock`, `SetMocks`, `DeleteMock` | Replies that are made up on the device |

## Where it shows
| App | DevTools | Live watcher |
|---|---|---|
| Phone | A sheet over the app, half or full | Sticks to an edge of the app |
| Wide tablet | A window inside the app | Sticks to an edge of the app |
| Computer | A window of its own, which may be beside the app | A small window of its own |

A window fades while the app is used, and comes back under the pointer. Pass `ownWindow = false` to keep it inside the app on a computer too, as the tests do.

## Changing it
- `ui/` holds the theme and components. Colors are named in `ui/Theme.kt` and nowhere else.
- Texts are in `values` and `values-id`.
- `tests/devtools.test.mjs` checks that nothing of the app gets in here.

```bash
cd apps && ./gradlew :devtools:desktopTest
```

It also draws every screen into `build/screens`. Look at them.
