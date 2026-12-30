# Deployment

This directory holds infrastructure and deployment configurations for Rabistha.

## Local Development

- `docker-compose.local.yml`: Runs PostgreSQL 18 bound strictly to `127.0.0.1:${POSTGRES_PORT:-5432}`, using the official PostgreSQL 18 data volume path `/var/lib/postgresql` (where `PGDATA` defaults to `/var/lib/postgresql/18/docker`).

Start local PostgreSQL from the repository root:

```bash
docker compose --env-file .env -f deploy/docker-compose.local.yml up -d
```

## Production & Staging

Production server configuration (Caddy with Cloudflare Origin certificate + Authenticated Origin Pulls, `systemd` service units, firewall rules, automated security updates, and encrypted WAL/base backups to R2) will be added in a later deployment step after explicit owner approval.
