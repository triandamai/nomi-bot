# Deploying

A tag deploys. Whatever has no secrets yet is skipped, with a note on the run, so a new repo stays green.

| Tag | Does |
|---|---|
| `v1.2.3-staging1` on the staging branch | Tests, then backend and website on staging |
| `v1.2.3` on `main` | Tests, then backend and website in production |
| `apps-v1.2.3` on `main` | Tests, then builds the apps and attaches them to a GitHub release |

The website goes after the backend, because it may need something new from it. The backend updates its database when it starts.

## Secrets and variables
In GitHub: Settings, Secrets and variables, Actions. The ones for staging start with `STAGING_`, for example `STAGING_SERVER_URL`. Cloudflare's are shared.

| Name | Kind | For |
|---|---|---|
| `SERVER_URL` | Variable | The backend's address, such as `https://api.example.com`. Used by the website and the apps |
| `SHIPYARD_REGISTRY_HOST`, `SHIPYARD_REGISTRY_KEY`, `SHIPYARD_IMAGE_PREFIX` | Secret | Where the images `backend` and `broker` are stored |
| `SHIPYARD_BACKEND_DEPLOY_HOOK` | Secret | The address that starts the new backend. It gets the tag |
| `STORAGE_URL` | Variable | Where files are, the same as `S3_ENDPOINT` of the server. Without it the website doesn't offer files |
| `CLOUDFLARE_API_TOKEN`, `CLOUDFLARE_ACCOUNT_ID` | Secret | The website. The token needs permission to edit Workers |
| `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` | Secret | Signing Android. Keep the key somewhere safe as well: without it, nobody can update the app |

The iOS app isn't signed, and neither are the ones for macOS and Windows. Sign the iOS app with your Apple account before it goes to the App Store.

## Settings of the server
`backend/.env.example` lists them all. In production:

- `ENVIRONMENT=production`. The server then refuses to start without email, or with unsafe settings.
- `TOKEN_SECRET`, `BROKER_TOKEN_SECRET` and `BROKER_API_TOKEN` are three different ones, each from `openssl rand -hex 32`.
- `BROKER_URL` is `mqtts://…` and `BROKER_WEB_URL` is `wss://…/mqtt`, since apps and browsers get these.
- Check that it runs at `/healthz`.

## Storage for files
Any S3-compatible storage, such as Cloudflare R2 or Amazon S3. Leave its settings out to turn files off.

1. Create a bucket, one for each environment. Keep it private.
2. Create a key that may read and write objects in that bucket, and nothing else.
3. Set `S3_ENDPOINT`, `S3_REGION`, `S3_BUCKET`, `S3_ACCESS_KEY` and `S3_SECRET_KEY` on the server. The endpoint has no bucket in it. Phones and browsers must reach it too.
4. Set the variable `STORAGE_URL` to the same endpoint, for the website.
5. Allow the website's address in the bucket's CORS rules, or uploads from a browser fail:

```json
[{ "AllowedOrigins": ["https://app.example.com"], "AllowedMethods": ["PUT"], "AllowedHeaders": ["content-md5"], "MaxAgeSeconds": 3600 }]
```

6. Add a rule to the bucket that removes unfinished multipart uploads after 31 days. The server gives up on them after 30.
7. Try the bucket before the first release. This writes a few small files and removes them:

```bash
cd backend && TEST_S3_ENDPOINT=… TEST_S3_BUCKET=… TEST_S3_ACCESS_KEY=… TEST_S3_SECRET_KEY=… cargo test -p foundation-storage
```

`FILES_LARGEST_MB` and `FILES_WORKSPACE_MB` set how much people can store. A deleted file or note counts for 30 more days.

## The broker
Run the image `broker` with the same `BROKER_TOKEN_SECRET` and `BROKER_API_TOKEN` as the server. Put TLS in front of port 1883 for apps and port 8080 for browsers. Port 6060 controls the broker, so only the server may reach it.

A release stores a new image of the broker but doesn't start it, because that disconnects everyone for a moment. Start it yourself after changing `infra/broker/`. Apps reconnect and catch up on their own.

## Signing in with Google
It is off until the server has keys, and then its button appears everywhere.

1. In the Google Cloud console, make an OAuth client of the type "Web application". One is enough for the website and all apps.
2. Give it the redirect address `<WEBSITE_URL>/google/callback`.
3. Set `WEBSITE_URL`, `GOOGLE_CLIENT_ID` and `GOOGLE_CLIENT_SECRET` on the server. Leave out `GOOGLE_AUTH_URL` and `GOOGLE_TOKEN_URL`, which are for the stand-in.
