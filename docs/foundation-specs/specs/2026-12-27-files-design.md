# Files: design

Status: waiting for approval. The choice of S3-compatible storage was made on 2026-12-27.

People attach files to records, also offline. The bytes go straight between the device and S3-compatible storage. Our server only decides who may do that, and keeps a small record of each file.

Goals: a picked file shows at once; a lost connection continues instead of starting over; big files never hold up other changes; nobody outside the workspace can open a file.
Not goals: uploading while a phone app is closed, editing files, sharing a file by public link, scanning for viruses.

## Approaches
| | For | Against |
|---|---|---|
| **Straight to storage with signed links (chosen)** | The server stays light, large files can continue, and any S3-compatible provider works | Storage must be reachable from devices, and needs CORS for the website |
| Through our server | One address | Every byte passes the server twice, and a broken upload starts over |
| Inside our messages | Nothing new | 1 MB at most, and it blocks the queue of commands |

## Storage
Only what S3, Cloudflare R2 and RustFS all do: `PutObject`, `GetObject`, `HeadObject`, `DeleteObject`, multipart uploads, and signed `PUT` and `GET` links. No form uploads (`POST`), since R2 doesn't have them.

| Where | What |
|---|---|
| Development and tests | RustFS in `infra/compose.yml`, at a fixed version. MinIO, the usual choice, was archived in 2026 |
| Production | Any S3-compatible bucket, such as R2 |
| Server | The `rusty-s3` crate. It only signs, and our own HTTP client sends |

Settings: `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY`, `S3_SECRET_KEY`. Without them, files are off: the server starts, and no attach button appears, the same as for signing in with Google. Some without the others is an error at start-up.

The bucket is private. A file is stored as `{workspace id}/{file id}/file`, never under its name.

## The record
`files` is a feature like `notes`: ids from the device, versions, change log, markers for deleted ones, and restoring for 30 days.

| Field | Holds |
|---|---|
| `id`, `workspace_id`, `version`, `updated_at_ms` | As everywhere |
| `owner_feature`, `owner_id` | What it is attached to, such as `notes` and a note's id |
| `name`, `type`, `size` | As the person picked it |
| `ready` | The bytes have arrived |
| `has_preview` | There is a small picture as well |

The file points at the note, not the other way round. So two people can add files to one note at the same moment without a conflict, and adding one doesn't change the note.

When a note is deleted its files stay, so that undo brings back everything. They go when the note's content is erased after 30 days.

## Uploading
1. **Add.** The SDK copies the file into its own folder and makes the record. The screen shows it. `files/Create` joins the normal queue: it is small, and safe to repeat.
2. **Ask.** `files/Upload` checks the role, the size and the room left, and answers with links for the parts that storage doesn't have yet. Up to 8 MB is one part, larger files have parts of 8 MB.
3. **Send.** The device sends the parts to storage, two at a time. After an interruption it goes back to step 2, so it only sends what is missing.
4. **Finish.** `files/Finish` puts the parts together, compares the size with what was announced, sets `ready` and records the change. Doing it twice is harmless.
5. Other devices hear of it through the usual signal.

- Uploads have their own worker, beside the queue of commands. A note arrives at once, and its file may follow later.
- Upload links work for 15 minutes, for one part of one file. Its type, its length and a checksum (`Content-MD5`) are part of the signature. A finished file can't be replaced through an old link.
- The server asks storage which parts have arrived. It doesn't believe the device, and the device doesn't have to remember.
- Storage forgets unfinished parts after 7 days. The device then sends all of them again from its copy. A file that never arrived is deleted after 30 days.

## Opening
- `files/Link` checks the role and gives a link that works for 5 minutes. Only pictures open in place. Everything else downloads, so a file can't run as a web page.
- The SDK keeps what was opened for offline use, up to 500 MB, and drops what wasn't opened for longest. A file that hasn't been uploaded is never dropped.
- Leaving a workspace or signing out erases these copies.

## What screens see
`file_transfers` is answered on the device only, like `note_drafts`.

| Command | Does |
|---|---|
| `Add(path, owner)` | Copies and starts |
| `List(owner)`, can be watched | Every file with its state: waiting, uploading with percent, ready, on this device, or failed with a reason |
| `Open(id)` | Gives a path on the device, after downloading if needed |
| `Retry(id)`, `Remove(id)` | |

Progress is reported at most four times a second.

## Previews
The sender makes a JPEG of at most 512 pixels from JPEG, PNG and WebP pictures: the SDK in the apps, the browser on the website. Other files show an icon. Lists only ever load previews.

A picture is stored exactly as it was picked. That includes the place where it was taken, if the phone wrote it into the file.

## Limits
| Limit | Default |
|---|---|
| One file | 50 MB |
| One workspace | 1 GB, counting what is still uploading |
| Files on one record | 20 |

The first two are settings of the server. The SDK checks the first before copying, so the person hears it at once.

## Website
Online only. It uploads from the browser with the same links, shows progress, and continues while the page is open. The bucket needs a CORS rule for the website's address, and the website's content policy has to allow the storage address.

## Known traps
- A signed link contains the storage's host. On an Android emulator `localhost` is the phone itself, and changing the host breaks the signature. In development the SDK connects to the server's address instead, and keeps the host as it was signed.
- RustFS says that listing parts has unusual cases. The first step of the plan tests exactly what we use, before anything is built on it.
- Before the first release, the same tests run against a real bucket at the chosen provider.
