---
name: compose-ui
description: How the Android, iOS and desktop apps are built with Compose Multiplatform. Use when adding or changing a screen, a view model, a shared component or a translation, or touching the apps folder.
---

# Apps in Compose

Read `DESIGN.md` for how things should look. Copy `apps/shared/feature/projects` for how they are built.

## Where things go
| Path | Holds |
|---|---|
| `apps/shared/designsystem` | Everything visual that is shared. Names start with `Ui` |
| `apps/shared/driver` | Typed commands and watches of the SDK, and its status |
| `apps/shared/feature` | One module per feature: view models, screens, places, texts, tests |
| `apps/shared/navigation` | `Navigator`, and two panes on a wide screen |
| `apps/shared/files` | Attaching, showing and opening files, for any feature |
| `apps/shared/testing` | A pretend server and pictures of screens |
| `apps/devtools` | The debug-only inspector, a library of its own. It uses nothing from `apps/shared`, and only `DevToolsEntry.kt` in `apps/shared/app` connects it |
| `apps/shared/app` | Joins the features: their Koin modules (`Modules.kt`), places (`Places.kt`) and entries (`App.kt`) |
| `apps/androidApp`, `apps/iosApp`, `desktop/` | Only what starts the app on that system |

Features don't depend on each other. What one opens in another goes through `App.kt`.

## How a feature is built
The SDK is the data and domain layer: it holds every rule and works offline. So there are no repositories or use cases in Kotlin. The apps are MVVM on top of it.

| File | Holds |
|---|---|
| `OrdersViewModel.kt` | The only file that calls the SDK and knows Protobuf. One `OrdersUiState`, and a function per action |
| `OrdersScreen.kt` | `OrdersRoute` gets the view model from Koin. `OrdersScreen` gets the state and callbacks, and draws |
| `OrdersPlaces.kt` | The `@Serializable` places (`OrdersPlace : NavKey`), how to save them, and their entries for Navigation 3 |
| `OrdersModule.kt` | `fun ordersModule() = module { viewModelOf(::OrdersViewModel) }`. Never a `val`, which would keep its objects for the next app that is made |

`tests/apps.test.mjs` checks these borders and names.

## Adding a screen
1. Create a module with `foundation.feature` in its `build.gradle.kts`, and add it to `apps/settings.gradle.kts` and `apps/shared/app/build.gradle.kts`.
2. Write its test, then the view model, screen, places and module.
3. Add its module to `Modules.kt`, its places to `Places.kt` and its entries to `App.kt`. A place missing from `Places.kt` compiles, but would stop the app when the system saves it. `tests/apps.test.mjs` finds it.

## View models
- Named `<Name>ViewModel`, in a file of its own, with one `val state: StateFlow<<Name>UiState>`. A list that is `null` is loading; an empty list is empty.
- The state holds classes of the feature, never Protobuf. Map them at the bottom of the file, such as `private fun Order.shown() = OrderItem(…)`.
- With many actions, put them in an interface such as `SettingsActions`, which the view model implements and the screen takes.
- What a place brings along comes last in the constructor: `viewModel { (id: String) -> OrderViewModel(get(), id) }` and `koinViewModel { parametersOf(id) }`.
- Show what the SDK reports: `driver.orders.watchList(…)`. It reports again after every change, from this device or another, and works offline.
- Rules, sorting, saving and conflicts belong in the SDK. If a view model has a timer or compares versions, move that there.
- Commands such as `driver.orders.create(…)` return once the change is saved on this device. They throw `Refused`. Catch it and keep the key in the state. The screen shows `reasonText(key)`, never the key.
- Never show a spinner for a change to a feature that works offline. It is already done.
- What needs the browser, such as signing in with Google, goes through `driver.browser.visit`. It waits until the website sends the person back.
- Don't read again after a command. The watch reports the change.
- What needs a connection answers `offline`, and its text says so. Show it where the button is.
- Hand every change of a text to the SDK as it's typed, in the app's scope, and close it when the screen closes. `NoteViewModel` shows how. The SDK decides when to save.

## Screens
- A route takes callbacks such as `onOpen`. Only the entries in `OrdersPlaces.kt` use the `Navigator`.
- Build from Ui components and `Ui.colors`. There is no Material library, and none may be added.
- Colors and sizes come from `web/src/lib/ui/tokens.css`. Change them there and run `node scripts/tokens.mjs`. Never edit `Tokens.kt`.
- Every text is in two `strings.xml` files, English in `values` and Indonesian in `values-id`.
- Loading, empty, failed, filled and narrow all need a design. Use `UiSkeleton`, `UiEmpty`, `UiNotice` and `UiPage`.
- Put a dialog's or card's buttons in `UiActions`. It stacks them in narrow places.
- An icon button always has a label. A field already reads its own label aloud.

## Files
Add `:shared:files` to the module's `build.gradle.kts`. Give the route a `FilesViewModel` for its record, and place `AddFilesButton`, `FileList` and `FilesToast`. `NoteScreen.kt` shows how. The server must allow it first: see `WITH_FILES` in `docs/adding-a-feature.md`.

- `driver.files` chooses and opens files on this device. `driver.fileTransfers` is the SDK. Screens use neither directly.
- On a computer only harmless kinds of files are opened. Anything else is shown in its folder, since opening a program would run it.

## Tests and pictures
`screenTest(Size.Phone, screen = { … }) { … }` runs a screen against `FakeServer`, which reports to watches like the SDK. Call `server.changed()` after changing its data from outside. Wait for loaded text with `seen("…")`.

`pictures("orders", screen = { … })` draws the screen at 320, 390, 820 and 1280 in both themes into the module's build folder under `screens`, and fails if text runs out of its box. **Look at them.** A passing test doesn't mean it looks right.

```bash
cd apps && ./gradlew desktopTest
```

## Running
Start the server first: see the commands in `AGENTS.md`.

| App | How |
|---|---|
| Desktop | `cd desktop && cargo run` (native GPUI app) |
| Android | `./gradlew :androidApp:installDebug` |
| iOS | Open `apps/iosApp/iosApp.xcodeproj`. After changing `project.yml`, run `xcodegen generate` there |

Name, version and addresses are in `apps/gradle.properties` for every app. A release needs `app.serverUrl.release` with an https address, and refuses to build without it.
