---
name: rabistha-backend
description: Use for any Rust API, database, jobs, payment, shipping, image, email or deployment work in the Rabistha repository.
---

# Rabistha backend (Rust)
Follow `rabistha-core` first.

## Stack
Rust (pin in `rust-toolchain.toml`, 1.94 or newer), Axum 0.8, Tokio, SQLx 0.9 (PostgreSQL), apalis 1.x with apalis-postgres, tower-http, serde, validator, thiserror, tracing, utoipa, argon2, libvips.
- These core crates were compile-checked together in December 2026. Commit `Cargo.lock`; upgrade deliberately.
- Many online examples use older versions (Axum path `{id}` not `:id`; apalis 1.x differs from 0.x). Read docs.rs for the locked version.

## Layout
`src/{main,app,config,error,state}.rs`, `src/middleware/`, `src/jobs/`,
`src/modules/{auth,users,catalog,cart,wishlist,orders,payments,shipping,tax,invoices,returns,reviews,media,newsletter,content,support,admin}/{routes,handlers,service,repo,dto}.rs`, `migrations/`, `tests/`.
Handler (HTTP) -> service (rules, transactions) -> repo (SQL only). One modular app, no microservices.

## Code rules
- `#![forbid(unsafe_code)]` in our crate. No `unwrap`, `expect` or `panic` in request paths.
- One `AppError` mapping to the API error shape. Request IDs and structured logs.
- Typed config from environment; refuse to start if anything is missing. `.env.example` has no real values.
- Body size limits, request timeouts, graceful shutdown, `/health/live` and `/health/ready`.
- Small DB pool (start at 10). Hash passwords and process images off the async threads, with limited concurrency (1 image job at a time).

## Database
- UUID or bigint keys, `timestamptz`, `BIGINT` paise, foreign keys, unique and check constraints (stock >= 0), indexes for real query paths.
- Tables include: users, roles, permissions, sessions, otp_codes, addresses, categories, products, variants, price_history, media, carts, cart_items, wishlists, orders, order_items, measurements, stock_reservations, payments, webhook_events, refunds, invoices, credit_notes, invoice_counters, returns, reviews, pincodes, shipping_rates, tax_rates, subscribers, consents, grievances, content_pages, audit_log.
- Orders and invoices snapshot names, prices, tax, shipping and address.
- Forward-only migrations. Make them backward compatible (add, migrate, remove later).
- Use `cargo sqlx prepare`, commit `.sqlx/`, set `SQLX_OFFLINE=true` in CI builds.

## Auth and OTP
- Argon2id. OTP: 6 digits from a secure generator, stored as HMAC with a server secret, 10 minute expiry, single use, 5 attempts, resend cooldown, daily cap per email and IP.
- Verify Turnstile server side on web signup, login, OTP and newsletter. Before building v1 auth, decide the mobile equivalent (Turnstile in a WebView or app attestation) so the app does not need a breaking change.
- Client IP: trust `CF-Connecting-IP` only because the firewall admits Cloudflare alone; the SvelteKit server forwards it on internal calls.
- Guest carts use a random cookie token and merge on login. Carts expire by job.

## Checkout (state machine)
Fulfilment: `pending -> paid -> processing -> shipped -> delivered`; `pending -> expired/cancelled`; `expired -> paid` (late payment); `paid/processing -> cancelled`. Refunds (full or partial, per item) are tracked separately, so any captured payment can be refunded, including after delivery. Transitions go through one service, lock the order row and are logged.
`razorpay_payment_id` is unique; an extra captured payment on a paid order is refunded. Each refund has a unique internal ID, checked with Razorpay before any retry.
If a redirect `callback_url` is used (in-app browsers), that route skips cookie and Origin checks, trusts only the Razorpay signature and returns 303 to the order page.
1. Reprice from the database. Require an idempotency key from the client.
2. In one transaction, reserve stock with a conditional update and create the pending order with an expiry.
3. Create the Razorpay order outside that transaction, with the server amount. Enable auto-capture.
4. Client callback: verify signature; treat as a hint until the payment is confirmed captured.
5. Webhook: verify `X-Razorpay-Signature` (HMAC-SHA256 of the raw body with the webhook secret). Store it with unique `x-razorpay-event-id`, return 2xx within 5 seconds, process in a job. Events repeat and arrive out of order.
6. Check amount, currency and order id before marking paid.
7. Reconciliation job asks Razorpay about pending orders before expiring them.
8. Payment after expiry: re-reserve if stock exists, else refund and notify.

## Shipping
Pincode -> zone. Base rate for first 500 g plus rate per extra 500 g or part. Overrides, free-shipping threshold, blocked pincodes, delivery days. Volumetric weight (cm3 / 5000 = kg) if larger. Unknown pincode: refuse with a clear message.

## Media
- Check real content type, size and pixel count. Random names. Re-encode to WebP, strip metadata, several widths; large size about 200-300 KB without losing embroidery detail.
- Review video goes straight to R2 with a short-lived presigned URL, with type and size limits; verify after upload. Reviews are moderated before publishing.
- Return photos and unmoderated review media are private: never under `/media/*`; serve through authorised routes or short-lived signed URLs.
- R2 uploads use presigned PUT with signed `Content-Type` and `Content-Length`, plus a matching CORS rule.
- libvips parses untrusted files: accept only JPEG, PNG, WebP; set `VIPS_BLOCK_UNTRUSTED=1`; enable Ubuntu Pro (`esm-apps`) for its security fixes; run processing under systemd memory and sandbox limits.

## Email and jobs
SES for OTP and order mail (request production access early); Brevo for newsletter with double opt-in and unsubscribe. SPF, DKIM, DMARC. Handle bounces and complaints. Jobs are idempotent, retried with backoff, and failures are visible in admin.

## Tests and CI
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` against real PostgreSQL, `cargo audit`.
Must cover: OTP limits, role and ownership checks, GST and shipping boundaries, two buyers for the last item, duplicate and out-of-order webhooks, invoice numbering under concurrency.

## Deployment (`deploy/`)
- Build on GitHub `ubuntu-24.04` runners, install libvips dev package; never compile on the server.
- Caddy with a Cloudflare Origin certificate, SSL Full (strict), and Authenticated Origin Pulls with our own client certificate required by Caddy. systemd units, non-root user, restart on failure.
- Firewall: 80/443 from Cloudflare ranges only; SSH keys only. 2 GB swap. Automatic security updates. Synchronised clock.
- Keep redacted security logs for at least 180 days (ship to storage before local rotation). Write an incident runbook that meets the CERT-In 6 hour reporting rule; confirm log location rules with the lawyer.
- Release: backup, migrate, switch symlink, health check, roll back the binary if it fails.
- Staging uses its own database, test keys and a protected subdomain.
- Continuous encrypted WAL archiving plus nightly base backup, and media sync, to R2, with retention. The tested restore runbook also imports Razorpay payments made since the restore point and moves invoice counters past the last issued number. Alerts for downtime, disk, failed backups and failed jobs.
