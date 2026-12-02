<!-- Generated from the built-in packs by crates/forge-packs/tests/spec_tables.rs; do not edit. Regenerate: FORGE_BLESS=1 cargo test -p forge-packs --test spec_tables -->

## 13. Packs and rules: `ai-models`

### ai-models

Code that calls AI models (Anthropic, OpenAI, the SDKs and frameworks built on them, and a local Ollama server).

Detected by: a dependency on one of `anthropic` (PyPI), `openai` (PyPI), `pydantic-ai` (PyPI), `litellm` (PyPI), `langchain-anthropic` (PyPI), `langchain-openai` (PyPI), `@anthropic-ai/sdk` (npm), `openai` (npm), `ai` (npm), `@ai-sdk/anthropic` (npm), `@ai-sdk/openai` (npm), `@langchain/anthropic` (npm), `@langchain/openai` (npm), `ollama` (PyPI), `ollama` (npm).

| Rule | Description | Scope | Enforced by |
|---|---|---|---|
| `ai-models/deprecated-model-ids` | A quoted model id that its provider deprecated (still served until its retirement date: claude-sonnet-4-5, gpt-5, o3, gpt-image-1.5, ...) is reported with its date and replacement, a retired id that is also a deployment or setting name (gpt-4, o1) with a current model, and a dated Claude id that is no published model (claude-opus-5-5-20260401) with the advice to use the alias. Ids as of 2026-10-26, from the providers' deprecation pages; an id published later than that is reported too, hence advice. | any: `**`, `!**/*.{md,mdx,rst,adoc}`, `!**/README*`, `!**/CHANGELOG*`, `!**/docs/**`, `!**/doc/**` | grep advise 32 patterns rendered from `models.tsv`<br>advice, never blocks |
| `ai-models/model-ids` | No retired model id in a string literal: Anthropic's and OpenAI's retired models fail every call. Use a current model (claude-opus-5-5, claude-sonnet-5-5) or its alias. | any: `**`, `!**/*.{md,mdx,rst,adoc}`, `!**/README*`, `!**/CHANGELOG*`, `!**/docs/**`, `!**/doc/**` | grep forbid 44 patterns rendered from `models.tsv` |

### ai-models/ollama

Code that calls a local Ollama server (its Python or JavaScript client).

Detected by: a dependency on one of `ollama` (PyPI), `ollama` (npm).
Child of `ai-models`: active only where it is.

No rules of its own.

| Capability (§20) | Description | Delivered | Relevant when | Active when |
|---|---|---|---|---|
| `ai-models/ollama/ollama-check` | Checking code that calls a local Ollama server against the running server, with the ollama CLI and curl. | on-demand | The task builds, changes or debugs code that calls a local Ollama server or a model served by Ollama. | wherever its pack is |
