---
name: add-feature
description: How to add a feature to every side at once, by hand or with the optional script. Use when starting a new kind of data, such as orders or customers, or when asked to scaffold or generate a feature.
---

# Adding a feature

Two ways, equally good. Ask which one only if it isn't clear.

- **By hand**, following [the guide](../../../../docs/adding-a-feature.md). Better when the feature isn't a list of records in a workspace.
- **With the script**, which writes a first version. Better for ordinary records, so work can start at the rules and the screens.

## The script
```bash
scripts/feature new orders --fields "title:text, total:money, paid:bool, note:text?" --dry-run
```

| Type | Holds |
|---|---|
| `text` | Up to 2,000 characters. Searchable |
| `int`, `bool` | A whole number, yes or no |
| `money` | Whole minor units, such as cents. Add an `enum` or `text` for the currency if there is more than one |
| `date`, `datetime` | A day without a time, a moment |
| `enum(new\|paid)` | One of these, stored as a number |
| `ref(customers)` | One record of another feature, in the same workspace |

A `?` at the end makes a field optional.

| Option | Does |
|---|---|
| `--ui compose`, `web`, `all` | Also writes a list screen. Ask before using it: the look is a design decision |
| `--files` | Lets people attach files to each record. The server then takes them; put them on your screens as the `compose-ui` and `svelte-ui` skills say |
| `--only backend` | Leaves out everything on the device |
| `--one person` | What one of them is called, when it isn't the name without its s |
| `--dry-run` | Lists the files without writing them |

It writes the messages, table, server, offline part and tests, and adds one line to each list. It never overwrites, and runs once per feature. If it doesn't recognise a list, it prints the line to add.

## Afterwards
The code belongs to the project like any other. There is nothing to run again.

1. Run the tests it wrote. They need `docker compose -f infra/compose.yml up -d --wait --build`.
2. Read `service.rs` and change what the business does differently: who may do what, limits, what follows from what. Write the test first.
3. Change the messages and the migration freely until they are released. Then only add to them.
4. If people write long text in it, give it drafts like the ones of `notes`.
5. Design the screens with the `compose-ui`, `svelte-ui` and `design-taste` skills. Translate the Indonesian texts.

Never add a check, comment or marker that tells whether the script was used.
