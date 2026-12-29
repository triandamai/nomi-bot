# Client and Backend Boundary

A branch that starts in `web/` or `apps/` doesn't change `backend/`, not even when the API lacks something the design needs.

1. Record what is missing in a `BACKEND_TODO.md` at the top of the client folder: what the screen needs, the request and answer you expect, and which screen is waiting.
2. Leave that step out of the interface. Never stub it or fake it.
3. The backend owner (`.github/CODEOWNERS`) is the exception. They make the change, delete the entry, and put the `backend-from-client` label on the pull request.

CI fails a pull request that changes `backend/` together with `web/` or `apps/` without that label. A feature built across all layers in one go, by hand or with the generator, needs the label too.

`sdk/` and `proto/` are shared, so either side may change them.
