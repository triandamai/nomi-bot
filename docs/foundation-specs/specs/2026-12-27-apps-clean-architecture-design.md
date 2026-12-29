# Clean architecture in the apps

## Why
The next app starts from this one, so its features should have a structure people know: clean architecture with MVVM, Koin and Navigation 3. The SDK keeps all logic for syncing and working offline. That doesn't change.

## Today
- Koin 4.2 and Navigation 3 are in use, but wired in one place: `Parts.kt`, `Routes.kt` and `App.kt` know every feature.
- `NotesModel` and the others call the SDK's driver directly, and screens draw generated Protobuf classes. A change to a `.proto` reaches the screens.
- One screen reads up to three states from its model.

## A feature
```
feature/notes/
  NotesViewModel.kt   calls the SDK, holds one NotesUiState
  NotesScreen.kt      NotesRoute gets the view model from Koin, NotesScreen draws the state
  NotesPlaces.kt      its places and entries for Navigation 3
  NotesModule.kt      its Koin module
```
- **The SDK is the data and domain layer.** It is written in Rust, holds every rule, and works offline. There are no use cases or repositories around it (decided 2026-12-27): they would only pass calls on.
- **A `<Name>ViewModel`** is the only place that calls the SDK and knows Protobuf. It has one `StateFlow<<Name>UiState>`, made of our own classes, and a function per action.
- **A `<Name>Screen`** gets state and callbacks. It never sees the SDK or Protobuf, so a change to a `.proto` stops at the view model.
- **A `<Name>Route`** joins the two.

`:shared:files` is built the same way. What every feature needs to move between places is in a new module, `:shared:navigation`.

## Koin
Each feature has its own module, written as a function such as `notesModule()`: a `val` would keep its objects and hand them to the next app that is made. The app only lists them. The app's tests open every place, so a missing part shows.

## Navigation 3
- Each feature declares its places as `@Serializable` keys, and its entries in `notesEntries(navigator)`. `App.kt` only joins them.
- `rememberNavBackStack` keeps the place when the system closes the app. The hand-written saver goes away. This adds the `kotlinx-serialization` library.
- Tabs, two panes on wide screens and the animations stay as they are.

## Keeping it that way
- A check in CI fails when a file with a screen imports the SDK or Protobuf, when a feature imports another, or when a view model isn't named `<Name>ViewModel`.
- The generator writes the same files and registers one Koin module and one set of entries.
- The Compose skill and `docs/adding-a-feature.md` describe it.

## Approaches
1. **View models call the SDK directly** (chosen). Little code, and one border that matters: between view model and screen.
2. Domain, data and presentation, with repositories and use cases. Familiar, but the SDK already is the first two, so each feature would get classes that only pass calls on.

## Not part of this
The SDK, the server, the website, and how anything looks or behaves. What existing tests check stays the same. Only how they build a screen changes.
