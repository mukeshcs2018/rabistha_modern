# Deployment

This directory holds infrastructure and deployment configurations for Rabistha.

## Local Development

- `docker-compose.local.yml`: Runs PostgreSQL 18 bound strictly to `127.0.0.1:${POSTGRES_PORT:-5432}`, using the official PostgreSQL 18 data volume path `/var/lib/postgresql` (where `PGDATA` defaults to `/var/lib/postgresql/18/docker`).

Start local PostgreSQL from the repository root:

```bash
docker compose --env-file .env -f deploy/docker-compose.local.yml up -d
```

## Production & Staging

Production server configuration (Caddy with Cloudflare Origin certificate + Authenticated Origin Pulls, `systemd` service units, firewall rules, automated security updates, and encrypted WAL/base backups to R2) will be added in the deployment step after explicit owner approval.

**Server Provisioning Checklist (accumulated per build step):**
- **Media runtime (`Step 3B`):** Do **not** compile code or install `libvips-dev` / `libclang-dev` on the VPS (CI builds the release binary on `ubuntu-24.04`). Install only the `libvips42` runtime package on the Ubuntu 24.04 VPS, enable Ubuntu Pro (`esm-apps`) for `libvips` security fixes, create the `MEDIA_ROOT` directory on disk (served read-only at `/media/*` by Caddy), and set `VIPS_BLOCK_UNTRUSTED=1` plus `systemd` memory and sandbox limits on `rabistha-backend.service`.
