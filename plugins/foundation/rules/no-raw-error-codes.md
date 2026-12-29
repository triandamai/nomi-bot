# No Raw Error Codes in UI (Critical)

Alerts, banners, toasts, form errors and error screens never show raw HTTP status numbers or internal error names.

## Forbidden in the interface
- HTTP status codes (`400`, `401`, `403`, `404`, `409`, `410`, `429`, `500`, `502`, `503`), alone or with a name (`429 · too_many_codes`)
- Internal error names or details (`ERR_*`, `ECONNREFUSED`, SQL or Rust error text, stack traces)

## Required instead
1. Map every status and internal error key to plain copy in the translation files, in every supported language.
2. Say **what happened** and **what the person can do next**, for example "Couldn't sign you in. Check your email or try again." with a Retry button.
3. Keep codes in **server logs**, or as keys between server and client. Never render them.
4. Keep what the person typed or uploaded when a request fails.
