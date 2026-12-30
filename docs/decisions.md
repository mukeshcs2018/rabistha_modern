# Rabistha Architectural & Product Decisions

Every architectural, compliance, and product decision made by the owner is recorded here.

---

## Step 1 — Project Scaffold (2026-12-29)

### Accepted Baseline
- **Repository layout**: Monorepo with `backend/`, `web/`, `deploy/`, `docs/`, and `.github/workflows/` (`mobile/` to be added later).
- **Rust toolchain**: Pinned to current stable `1.101.0` in `backend/rust-toolchain.toml` (exceeding the `1.94` minimum).
- **PostgreSQL version**: Standardized on **PostgreSQL 18** (`postgres:18`) both locally (`deploy/docker-compose.local.yml`) and in CI (`.github/workflows/ci.yml`), mounting the official PostgreSQL 18 volume path `/var/lib/postgresql`.
- **Database pool initialization**: Constructed lazily (`connect_lazy_with`) with a bounded pool (`DB_MAX_CONNECTIONS=10`) and short `acquire_timeout` (`DB_ACQUIRE_TIMEOUT_SECS=2`) so `/health/live` stays healthy when PostgreSQL is unavailable and `/health/ready` fails quickly with `503`.
- **API error envelope & middleware hardening**:
  - Single `AppError` type serializing to `{"error":{"code","message","fields"}}` with no internal details exposed.
  - Framework rejections (oversized body `413`, request timeout `408`, method not allowed `405`, route not found `404`, bad input `400`/`422`, and caught panics `500` via `CatchPanicLayer`) all return the same JSON error envelope.
  - Incoming `x-request-id` headers are accepted only if ASCII alphanumeric plus `-`/`_`/`.` and length 1–64; otherwise a fresh UUIDv4 is generated. Query strings are never logged.
- **Web stack & env integration**:
  - SvelteKit `3.7.0` (Svelte 5 runes, configuration inside `vite.config.ts` rather than `svelte.config.js`) + TypeScript (`strict: true`) + Tailwind CSS v4 (`@tailwindcss/vite`) + `@sveltejs/adapter-node`.
  - Root `.env` is read directly by Vite (`envDir: '..'`), SvelteKit env loader (`sveltekit({ env: { dir: '..' } })` with `src/env.ts` / `$app/env/private`), and `adapter-node` (`node --env-file-if-exists=../.env build/index.js`), with `ORIGIN`, `HOST`, `PORT`, and `API_INTERNAL_URL`, plus a Vite dev proxy forwarding `/api` to `127.0.0.1:8080`.
- **CI**: GitHub Actions with `permissions: contents: read`, `--locked` Cargo checks (`fmt`, `clippy`, `test`, `build`), `cargo audit`, and web checks (`format:check`, `lint`, `check`, `test`, `build`, `npm audit`).

---

## Pending Owner Decisions (Do Not Assume)

These items from `rabistha-core` and `rabistha-backend` require explicit owner confirmation (or CA/legal review) before implementing their corresponding vertical slices:

1. **Catalog**: Meaning of `"single product (multiple colour)"`.
2. **Custom sizing**: Custom size price, required measurements, and lead time.
3. **Returns**: Return window duration (for defective or torn items).
4. **Shipping**: Ship-from pincode and shipping rate schedule / free-shipping threshold.
5. **Legal & GST**: Seller legal name, registered address, GSTIN, grievance officer contact, and CA confirmation on ambiguous inclusive garment prices (Rs 2,625.01–2,950) plus tax on shipping/custom work.
6. **Mobile anti-bot strategy**: Turnstile in a WebView vs app attestation before building v1 auth.
7. **Launch**: Target launch date and policy pages review.
