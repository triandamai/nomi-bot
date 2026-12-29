# Adding a feature

The steps by hand. `notes` is a finished example to copy from.

For ordinary records, a script can write a first version of all of this. It is optional, and the result is yours to change:

```bash
scripts/feature new orders --fields "title:text, total:money, paid:bool, note:text?"
```

The [add-feature skill](../plugins/foundation/skills/add-feature/SKILL.md) lists its types and options.

## 1. Describe it
Create `proto/orders.proto`, by hand or with `scripts/proto new orders`. Then:

```bash
scripts/proto gen orders
```

## 2. Store it
Add `backend/migrations/<time>_orders.sql`. Data that belongs to a workspace has a `workspace_id` that refers to `workspaces`.

## 3. Test it
Create `backend/features/orders/` with a `Cargo.toml` like the one in `features/notes`, and write `tests/orders.rs` first:

```rust
let app = app().await;
let ayu = Person::sign_up(&app, "ayu@example.com").await;
let order: Order = app.call("orders/Create", Some(&ayu.access_token), &request).await.unwrap();
```

## 4. Write it
`src/service.rs` implements the generated trait. The compiler lists what is missing.

```rust
impl OrdersHandler for Orders {
    type Context = RequestContext;
    type Error = AppError;

    async fn create(&self, ctx: &RequestContext, request: CreateOrder) -> Result<Order, AppError> {
        let me = ctx.user()?.user_id;
        let workspace_id = parse_id(&request.workspace_id)?;
        once(&self.db, ctx, async |tx| {
            require_member(&mut *tx, me, workspace_id, Role::Member).await?;
            let row = repo::insert(&mut *tx, …).await?;
            changes::record(tx, Change { workspace_id, feature: "orders", entity_id: row.id, version: row.version, deleted: false }).await?;
            Ok(order(row))
        })
        .await
    }
}
```

`once` makes the command safe to send twice. `changes::record` tells everyone's devices. The [realtime skill](../plugins/foundation/skills/realtime/SKILL.md) explains both.

`src/lib.rs` says what the feature is called, which makes it reachable at `/api/orders/{Method}`:

```rust
#[async_trait]
impl Feature for Orders {
    fn name(&self) -> &'static str {
        "orders"
    }

    async fn call(&self, ctx: &RequestContext, method: &str, payload: &[u8]) -> Result<Option<Vec<u8>>, AppError> {
        self.dispatch(ctx, method, payload).await
    }
}
```

## 5. Register it
- `backend/Cargo.toml`: one line under `[workspace.dependencies]`
- `backend/crates/server/Cargo.toml`: one line
- `backend/crates/server/src/lib.rs`: one line in the list in `AppState::new`

## 6. Check it
The commands are in the [backend skill](../plugins/foundation/skills/backend-rust/SKILL.md).

## 7. Let the apps use it offline
Create `sdk/features/orders/`, modelled on `sdk/features/notes`, and add it to `sdk/Cargo.toml`, `sdk/crates/sdk/Cargo.toml` and the list in `sdk/crates/sdk/src/lib.rs`. The [client SDK skill](../plugins/foundation/skills/client-sdk/SKILL.md) explains the parts.

Mark its reads with `// Can be watched.` in `orders.proto`, so that screens can follow them.

Skip this step for a feature that only makes sense online. The apps can call it anyway, and get `offline` without a connection.

## 8. Show it in the apps
Create `apps/shared/feature/orders/`, modelled on `apps/shared/feature/notes`. The [Compose skill](../plugins/foundation/skills/compose-ui/SKILL.md) explains the parts. A feature has four files:

| File | Holds |
|---|---|
| `OrdersViewModel.kt` | Calls the SDK, and turns what it reports into one `OrdersUiState` of your own classes |
| `OrdersScreen.kt` | `OrdersRoute` gets the view model from Koin. `OrdersScreen` draws the state |
| `OrdersPlaces.kt` | The places of the feature, and what is shown there, for Navigation 3 |
| `OrdersModule.kt` | Its Koin module |

```kotlin
// Show: reports again after every change, from this device or another. Works offline.
driver.orders.watchList(workspaceId = workspaceId).collect { report ->
    mutable.update { it.copy(orders = report.answer?.items?.map(Order::shown), problem = report.problem) }
}

// Change: returns once it's saved on this device. The SDK sends it when it can.
try {
    driver.orders.create(Uuid.generateV7().toString(), title, workspaceId)
} catch (refused: Refused) {
    mutable.update { it.copy(failed = refused.key) }
}
```

Then add one line for the feature to each of these:

1. The typed client to `Driver.kt`.
2. The module to `apps/settings.gradle.kts` and `apps/shared/app/build.gradle.kts`.
3. `ordersModule()` to `Modules.kt`, `ordersPlaces()` to `Places.kt`, and `ordersEntries()` with its tab to `App.kt`.

## 9. Show it on the website
Create `web/src/lib/features/orders/` and `web/src/routes/(app)/orders/`, modelled on the ones for `notes`. The [Svelte skill](../plugins/foundation/skills/svelte-ui/SKILL.md) explains the parts.

```ts
export const load: PageLoad = async ({ fetch, parent, depends }) => {
	depends('live:changes');
	const { workspace } = await parent();
	return { orders: await maybe(reads(Orders, fetch).list({ workspaceId: workspace.id })) };
};
```

Add the service to `web/src/lib/api/services.ts`, the texts to both files in `web/src/lib/i18n`, and the place to `web/src/routes/(app)/+layout.svelte`.

## 10. Let people attach files
Files are a feature of their own that points at records, so yours stays as it is.

1. Add `"orders"` to `WITH_FILES` in `backend/crates/server/src/lib.rs`. The table needs `id`, `workspace_id` and `deleted_at`.
2. In the apps, add the module `:shared:files` and put `AddFilesButton`, `FileList` and `FilesToast` on the screen. `NoteScreen.kt` shows how.
3. On the website, use `AddFiles`, `FileList` and `RecordFiles` from `web/src/lib/features/files`. `NoteEditor.svelte` shows how.
