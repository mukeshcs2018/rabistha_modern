# Rabistha

Online storefront for handcrafted women's clothing (embroidery, linen, and cotton).  
Currently at **Build Step 2A: Database Foundation** — Step 1 scaffold plus PostgreSQL migrations (`users`, RBAC roles/permissions, `sessions`, `otp_codes`, `audit_log`), explicit migration runner, and offline SQLx query cache (no auth or business endpoints yet).

## Repository Layout

- `backend/` — Rust + Axum API server (`127.0.0.1:8080`)
- `web/` — SvelteKit + TypeScript strict + Tailwind CSS (`adapter-node`, `127.0.0.1:3000`)
- `deploy/` — Local PostgreSQL 18 Docker setup and deployment notes
- `docs/` — Architecture & owner decision log (`docs/decisions.md`)
- `.github/workflows/` — CI checks (format, lint, tests, build, dependency audits)

## Prerequisites (WSL Ubuntu / Linux / macOS)

- **Rust** `1.101.0` (managed automatically via `backend/rust-toolchain.toml` and `rustup`)
- **`cargo-audit`** (`cargo install cargo-audit --locked`)
- **`sqlx-cli`** (`cargo install sqlx-cli --version 0.9.1 --locked --no-default-features --features postgres,rustls`)
- **Node.js** `>= 24.0.0` and `npm`
- **Docker** (for local **PostgreSQL 18**)

## Local Setup

### 1. Create local `.env`

```bash
cp .env.example .env
```

Review `.env` if you want to customize ports or credentials (never commit `.env`).

### 2. Start PostgreSQL 18

From the repository root:

```bash
docker compose --env-file .env -f deploy/docker-compose.local.yml up -d
docker compose --env-file .env -f deploy/docker-compose.local.yml ps
```

To stop PostgreSQL later (preserving the data volume):

```bash
docker compose --env-file .env -f deploy/docker-compose.local.yml down
```

### 3. Run Database Migrations Explicitly

The API server never runs migrations automatically on startup. Run them explicitly from `backend/`:

```bash
cd backend
cargo run --locked -- migrate
```

### 4. Run the Backend (`127.0.0.1:8080`)

```bash
cd backend
cargo run --locked
```

Verify health endpoints in another terminal:

```bash
curl -i http://127.0.0.1:8080/health/live
curl -i http://127.0.0.1:8080/health/ready
```

- `/health/live` returns `200 OK` even when PostgreSQL is down.
- `/health/ready` runs `SELECT 1` against PostgreSQL (`200 OK` when ready, `503` JSON error when unreachable).

### 5. Run the Web Frontend (`127.0.0.1:3000`)

In development (reads root `.env` and proxies `/api/*` to `127.0.0.1:8080`):

```bash
cd web
npm ci
npm run dev
```

Or build and run the `adapter-node` production server locally (reads `ORIGIN`, `HOST`, `PORT`, and `API_INTERNAL_URL` from root `.env`):

```bash
cd web
npm run build
npm start
```

## Verification Commands

### Backend (`backend/`)

```bash
cd backend
cargo run --locked -- migrate
cargo sqlx prepare --check -- --locked --all-targets
SQLX_OFFLINE=true cargo fmt --all -- --check
SQLX_OFFLINE=true cargo clippy --locked --all-targets --all-features -- -D warnings
SQLX_OFFLINE=true cargo test --locked --all-targets
SQLX_OFFLINE=true cargo build --locked --release
cargo audit
```

### Web (`web/`)

```bash
cd web
npm run format:check
npm run check
npm run lint
npm test
npm run build
npm audit --audit-level=high
```
