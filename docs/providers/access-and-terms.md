# Provider access, authentication, and usage boundaries

This document describes how NomiBot connects to provider APIs and user-installed runtimes. It is a practical integration summary, not legal advice. Recheck each linked provider's current terms before every release because plan entitlements, command-line interfaces, model catalogs, pricing, and product terms can change.

## Core rule

An API key, a consumer subscription, a provider account, and a local CLI login are different forms of access. NomiBot never converts one into another, scrapes browser cookies, extracts private CLI tokens, impersonates a provider client, or avoids a provider's authentication, quota, billing, or usage restrictions.

Direct API connections use the user's API credential and the provider's API billing/limits. A CLI connection launches the provider's unmodified CLI as the local user and relies on that CLI's own sign-in, credential manager, plan eligibility, and terms. NomiBot does not promise that a subscription can be used through an API.

## Direct API providers

| Connection | Authentication and account boundary | Discovery / health behavior |
| --- | --- | --- |
| Anthropic API | Requires a credential accepted by the Anthropic API. Claude.ai subscription access is not treated as an API key. | Lists models from the API when authorized; model-list success is not a guarantee that every model is available to every request. |
| OpenAI API | Requires an OpenAI API credential and follows API organization access/billing, separate from Codex CLI sign-in. | Uses the models endpoint; the returned catalog is scoped to the credential's organization. |
| Gemini API | Requires a Gemini API key. API quotas, billing, and data handling follow the associated Google AI Studio/Cloud project and selected tier. | Uses the configured endpoint and `x-goog-api-key` header; keys are not put in URLs. |
| OpenAI-compatible provider | Requires whatever credential the endpoint operator specifies; NomiBot does not infer provider entitlement from an endpoint URL. | The configured `/models` response is used when supported. A successful model-list request does not prove support for every generation feature. |
| Ollama / LM Studio | Uses the user's configured local endpoint; local availability and any endpoint authentication are user-controlled. | A local model-list request is a connection check for that endpoint, not a cloud subscription. |

Provider API credentials entered in desktop/daemon hosts are stored in the operating-system credential manager through `KeyringSecretStore`. If a protected credential manager is unavailable, NomiBot does not fall back to writing the secret in plaintext. Tests use fake HTTP servers and fake secret stores; they do not call provider production APIs.

## User-installed CLI runtimes

| Runtime | Supported path in NomiBot | Important boundary |
| --- | --- | --- |
| Claude Code | NomiBot launches the installed `claude` CLI in headless stream-JSON mode. The user signs in through Claude Code's own supported flow. | Claude Code supports Claude account plans, Console/API and certain cloud-provider setups with different billing/terms. If `ANTHROPIC_API_KEY` is set, the CLI may select API billing instead of subscription usage. Anthropic's product terms include conditions for embedding or running Claude Code from another product; maintainers must review those conditions before distributing or hosting such integration. |
| Codex CLI | NomiBot launches the installed `codex` CLI with `codex exec --json`. The user completes Codex's own `codex login` flow or configures its supported API-key flow. | ChatGPT plan usage and API-key usage have separate availability, limits, and billing. NomiBot does not promise access beyond what the user's selected OpenAI account permits. |
| Gemini CLI | NomiBot launches the installed official CLI and does not extract Google account credentials. | Subscription or account access is governed by Google's CLI/product terms; direct Gemini API access still requires its own API key and API billing/quota. |
| Antigravity CLI | NomiBot uses the official `agy` CLI headless invocation and relies on its cached user sign-in. Install from [Google's official download page](https://antigravity.google/download/). | Authenticate interactively with the official CLI before headless use. NomiBot does not read the CLI's keyring entry or claim to verify a live account from a local file. Model availability, plan quota, and usage terms remain controlled by Google. No manual auth-code entry is accepted or stored. |

The application currently displays local runtime/auth-material signals for some CLIs. Those signals are not provider-side validation and can become stale. For Antigravity, sign-in is managed by the official CLI and the app reports that the session was not checked. A successful runtime turn is the definitive connection check; failures are returned without including credentials. Model discovery is limited to commands or API endpoints that are implemented and documented; when a runtime does not expose a verified catalog, users should keep its default model rather than relying on a guessed command.

## Sources

- [Anthropic Claude Code authentication](https://code.claude.com/docs/en/authentication)
- [Anthropic Claude Code legal and compliance](https://code.claude.com/docs/en/legal-and-compliance)
- [Anthropic Claude Code subscription access](https://support.claude.com/en/articles/11145838-use-claude-code-with-your-pro-max-or-ultra-plan)
- [OpenAI Codex authentication](https://learn.chatgpt.com/docs/auth)
- [OpenAI Codex CLI](https://learn.chatgpt.com/docs/codex/cli)
- [OpenAI API model listing](https://developers.openai.com/api/reference/resources/models/methods/list/)
- [Gemini API model listing](https://ai.google.dev/api/models)
- [Gemini API pricing and tiers](https://ai.google.dev/gemini-api/docs/pricing)
- [Antigravity CLI headless mode](https://antigravity.google/docs/cli/headless/)
- [Antigravity CLI installation](https://antigravity.google/download/)

## Verification boundary

Automated tests cover local invocation construction, fixture-based CLI output parsing, API model-list behavior against mock servers, secret redaction, and keyring adapter contracts. Maintainer testing is still required for real sign-in, production account entitlements, OS keychain behavior on each supported platform, current provider terms, and live quota/error behavior.
