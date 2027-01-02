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

## Step 2A — Database Foundation (2026-12-30)

### Accepted Baseline
- **Tables added**: `users`, `roles`, `permissions`, `role_permissions`, `user_roles`, `sessions`, `otp_codes`, `audit_log` in forward-only SQLx migrations (`backend/migrations/0001_auth_rbac_audit_foundation.sql`, `backend/migrations/0002_seed_roles_permissions.sql`).
- **Case-insensitive unique user email**: Enforced at database level via `CREATE UNIQUE INDEX users_email_lower_uq ON users (LOWER(email))` with trimmed non-empty checks.
- **Hashed tokens & OTPs**: `sessions.token_hash` and `otp_codes.code_hash` enforce 32-byte `BYTEA` hashes (`octet_length(...) = 32`) with bounded expiry checks (`idle_expires_at <= expires_at` for sessions; `attempts <= max_attempts <= 5` for OTPs).
- **Seeded RBAC**: Roles `customer`, `staff`, and `admin` plus least-privilege permission mappings seeded idempotently with `ON CONFLICT DO NOTHING`.
- **Explicit migration execution**: `rabistha-backend migrate` (and `cargo run --locked -- migrate`) runs `MIGRATOR.run(&db)` explicitly; normal HTTP startup (`serve`) never auto-migrates.
- **SQLx offline builds**: Query metadata is committed under `backend/.sqlx/`, CI runs `SQLX_OFFLINE=true` and verifies `cargo sqlx prepare --check -- --locked --all-targets` against the migrated `postgres:18` service.

---

## Step 2B — OpenAPI, Auth, Sessions & First Admin CLI (2026-12-30)

### Accepted Decisions
- **Mobile Turnstile equivalent (Option 1A)**: Use **Turnstile in a WebView** on the future React Native + Expo mobile app, keeping a single uniform `turnstile_token` anti-bot contract across web and mobile v1 auth endpoints.
- **Step 2B email delivery (Option 2A)**: Use an `EmailSender` trait with a dev log sink allowed only in `APP_ENV=development` (fail-closed in `staging`/`production` until AWS SES is wired in the notifications step).
- **Sessions & CSRF**: Opaque 256-bit tokens stored only as 32-byte SHA-256 hashes (`sessions`), `__Host-rabistha_session` (`HttpOnly; Secure; SameSite=Lax; Path=/`) when `COOKIE_SECURE=true` (enforced in `staging`/`production`), `Authorization: Bearer` for mobile, idle + absolute expiry, and `Origin` checks against `TRUSTED_ORIGINS` on cookie-authenticated unsafe requests.
- **Admin access**: First admin is created via `rabistha-backend create-admin`; all admin accounts require Argon2id + ChaCha20-Poly1305 encrypted TOTP 2FA (passwordless OTP login blocked for TOTP/admin accounts).

---

## Step 2C — Customer Profile, Address Book & Admin RBAC/Audit Portal (2026-12-30)

### Accepted Baseline
- **Addresses table (`0003_addresses.sql`)**: Customer shipping addresses scoped strictly by `user_id` (`ON DELETE CASCADE`), Indian 6-digit pincode check (`^[1-9][0-9]{5}$`), `country = 'IN'`, and partial unique index `addresses_default_per_user_uq` guaranteeing at most one default address per customer atomically.
- **Session management**: Added authenticated `POST /api/v1/auth/sessions/revoke-all` so users can sign out of all devices.
- **Admin RBAC safety & cursor pagination**:
  - `GET /api/v1/admin/users`, `GET /api/v1/admin/users/{id}`, `POST /api/v1/admin/users/{id}/block`, `POST /api/v1/admin/users/{id}/unblock`, `PUT /api/v1/admin/users/{id}/roles`, `GET /api/v1/admin/audit-logs`.
  - All admin mutations record structured entries in `audit_log`; admins cannot self-block or demote the last active admin; promoting a user to `admin` via web requires enrolled TOTP (`totp_enabled = TRUE`), while initial/new admins are provisioned via CLI `create-admin`.
  - Admin list endpoints use keyset cursor pagination with bounded `limit` (default 20, max 100) and allow-listed filters.

---

## Step 3A — Catalog Foundation, Price History & Compliance Gate (2027-01-01)

### Accepted Decisions & Baseline
- **Active launch collections (`4`)**: `Co-ord Sets` (`co-ord-sets`), `Suits` (`suits`), `Dresses` (`dresses`), and `Bridal Co-ords` (`bridal-co-ords`). `Jumpsuits`, `Ethnic`, and `Western` are excluded from the catalog.
- **Single product (multiple colour)**: One product page (`/products/[slug]`) with color swatches; selecting a color updates the product photos, sizes, stock, and price on the same URL.
- **Custom sizing scope**: `products.allow_custom_size` boolean toggle is included in Step 3A; custom size price, measurements, and lead time will be finalized in the Cart/Custom-Size step.
- **Ambiguous GST band & prior-price discount rule**: Selling prices (`price_paise`) in `262_501..=295_000` paise (Rs 2,625.01–2,950.00) are rejected in admin and database constraints until CA guidance; every variant price write records `variant_price_history`, and public strikethrough prices show only the lowest recorded price in the previous 30 days when strictly above current price.
- **Legal compliance gate**: Products cannot move to `status = 'published'` unless all mandatory Indian e-commerce disclosure fields (`generic_name`, `net_quantity >= 1`, `material`, `care_instructions`, `country_of_origin`, `manufacturer_details`, `consumer_care_contact`, `manufacture_month_year`) are populated and at least one active variant exists.
- **SEO slug redirects**: Editing a published product slug stores the prior slug in `product_slug_redirects` so the storefront emits HTTP `301` redirects.

---

## Step 3B — Garment Media Upload, libvips WebP Pipeline, Job Worker & Galleries (2027-01-01)

### Accepted Baseline
- **Media processing & hardening**: Product photos accept JPEG, PNG, and WebP only (verified by magic bytes + pixel probe, bounded by `MEDIA_MAX_UPLOAD_BYTES` and `MEDIA_MAX_PIXELS`). `libvips` executes with `VIPS_BLOCK_UNTRUSTED=1`, normalizing colour profiles to sRGB, stripping EXIF/XMP/ICC metadata, and encoding random-UUID derivatives (`400w`, `800w`, `1400w` WebP targeting 200–300 KB without losing embroidery detail, plus `1200x630` JPEG OpenGraph image).
- **Async job queue (`apalis` + `apalis-postgres`)**: Image encoding runs off Tokio async HTTP threads via PostgreSQL-backed `apalis` jobs constrained to **concurrency = 1**, with schema setup executed strictly inside the explicit `migrate` CLI command.
- **Publish gate with photos**: Products may be published once legal disclosures and an active variant are complete while photos are uploaded asynchronously (Studio Admin displays an honest warning if 0 ready photos exist).
- **Gallery & colourway behaviour**: Uploaded photos optionally bind to a product `color_name` (or `NULL` for shared details) so selecting a colourway swatch updates the Embla gallery on the same canonical product URL.

---

## Step 4A — Shopping Cart, Custom Sizing & Wishlist (2027-01-01)

### Accepted Decisions & Baseline
- **Custom-size measurements & lead time**: Measurements are collected in **inches** with all **7 fields required** (`Bust`, `Waist`, `Hip`, `Shoulder`, `Sleeve length`, `Top length`, `Bottom length`), plus an optional tailoring note (`<= 300` chars). Customer accounts can also save reusable measurement profiles (`customer_measurements`). Custom-size garments carry a **5–7 extra business days** tailoring lead time.
- **Custom-size pricing & inventory**: Standard sizes `S`–`XL` share the colourway's S–XL base price. Custom sizing within the XL chart (`Bust <= 42"`, `Waist <= 36"`, `Hip <= 45"`) stays at the S–XL base price (`+0%`); any measurement above XL adds **`+15%`** over the colourway's S–XL base price. Custom-size items are **made-to-order** (available whenever the product is published with `allow_custom_size = TRUE` and the colourway has an active variant, without deducting ready-size inventory).
- **Schema (`0007_cart_wishlist.sql`)**: Added `carts`, `cart_items`, `customer_measurements`, and `wishlists`. Cart items never store frozen prices — every cart read reprices live from `product_variants` + custom-size surcharge rules and surfaces stock/availability/GST warnings.
- **Guest carts & auth merge**: Web guests receive an `HttpOnly; SameSite=Lax; Path=/` cookie (`__Host-rabistha_cart` when `COOKIE_SECURE=true`, `rabistha_cart` in dev) backed by a 32-byte SHA-256 `guest_token_hash` with 14-day expiry; mobile clients can send `X-Cart-Token`. Unsafe cookie requests enforce `Origin` validation; login, signup, and OTP login merge any active guest cart transactionally into the user's cart; a background cleanup loop prunes expired carts.

---

## Step 4B — Dynamic Shipping Zones, Pincodes & Rate Engine (2027-01-01)

### Accepted Decisions & Baseline
- **Dynamic free shipping at launch**: All shipping config (`shipping_settings`: `origin_pincode` defaulting to `302001`, `volumetric_divisor = 5000`, `free_shipping_enabled`, `free_shipping_threshold_paise`), courier zones (`shipping_rates`: first 500 g base rate + per extra 500 g slab rate + min/max delivery days + optional zone free-shipping threshold), and `pincodes` (serviceability flag, blocked reason, rate/ETA overrides, bulk upsert) are database-driven and editable in Studio Admin. Launch is seeded with `free_shipping_enabled = TRUE` and `free_shipping_threshold_paise = 0` (`₹0` shipping) until paid courier slabs are enabled.
- **Weight & serviceability rules**: Per-unit billable weight uses `max(weight_grams, ceil(L * W * H * 1000 / volumetric_divisor))` summed over the variant or active bag, billed in 500 g slabs (`ceil(grams / 500)`). Unknown or blocked pincodes are explicitly refused with a clear message (`serviceable = false`). Custom-sized garments add their **5–7 extra business days** tailoring notice alongside transit days.

---

## Step 4C — GST Tax Engine, Legal/Tax Settings & Boundary Guards (2027-01-01)

### Accepted Decisions & Baseline
- **Editable legal/GSTIN placeholders**: `store_tax_settings` singleton (`0009_tax.sql`) seeds editable placeholders (`legal_name` pending confirmation, blank/NULL `gstin`, dispatch state `Rajasthan` / code `08` matching `302001`, default HSN `6204`, invoice prefix `RBS`), updatable anytime in Studio Admin (`/admin/tax`) once registered details arrive.
- **Custom work & shipping GST modes (configurable in Studio Admin)**: Default `custom_work_tax_mode = 'included_in_garment'` (includes the `+15%` custom-size surcharge in the garment piece's slab price) and `shipping_tax_mode = 'exempt'` while launch shipping is `₹0`, both switchable in `/admin/tax` once the CA gives final written guidance.
- **Effective-dated GST rules & ambiguous-band guard**: `tax_rates` seeds women's garments (`HSN 6204`: `5%` up to `₹2,500` taxable value per piece, `18%` above), rejecting ambiguous tax-inclusive prices (`₹2,625.01–₹2,950.00` including discounted/custom-surcharged unit prices) in both tax preview/checkout and catalog admin, and splitting intra-state (`CGST + SGST`) vs inter-state (`IGST`).

---

## Step 5A — Checkout, Stock Reservation, Orders, Invoices & Razorpay (2027-01-02)

### Accepted Decisions & Baseline
- **Orders, reservations, payments & invoices (`0010_orders_payments_invoices.sql`)**:
  - Checkout requires authentication (`orders:create`; guest bags merge cleanly on login) and `Idempotency-Key`, re-pricing items, shipping, and GST strictly from PostgreSQL.
  - Ready-size items conditionally reserve stock in a single transaction (`product_variants.reserved_qty += qty`, `stock_reservations`, 15-minute expiry); custom-size garments remain made-to-order without deducting ready inventory.
  - Razorpay order creation (`payment_capture = 1` auto-capture) executes outside the reservation transaction via the `PaymentGateway` trait (`RazorpayHttpGateway` in staging/production/test-mode, mockable test double in integration tests).
  - Redirect `callback_url` (`POST /api/v1/checkout/razorpay/callback`) skips cookie/`Origin` checks, validates only the Razorpay HMAC signature, reconciles capture status server-to-server, and returns `303 See Other` to `/orders/{id}`.
  - Webhooks (`POST /api/v1/webhooks/razorpay`) verify raw-body `X-Razorpay-Signature` with constant-time compare, deduplicate on `x-razorpay-event-id` (`webhook_events`), enqueue `apalis-postgres` processing, and return `2xx` immediately.
  - Capture processing transitions `pending -> paid` (or handles late `expired -> paid` re-reservation with automatic refund if stock is gone, and auto-refunds duplicate captured payments) and allocates consecutive `<= 16`-character financial-year (`Asia/Kolkata`) invoice numbers (`invoice_counters` + `invoices`) inside the transaction.
- **Razorpay secrets policy**: Only empty placeholders live in `.env.example`; real test or live credentials belong strictly in gitignored `.env` / server secrets and never in git or client bundles.

---

## Step 5B — Admin Fulfilment, Refunds, Credit Notes & Printable GST Invoices (2027-01-02)

### Accepted Decisions & Baseline
- **Admin fulfilment workflow (`orders:read`, `orders:write`)**: Staff/Admin transitions (`paid -> processing`, `paid/processing -> shipped`, `shipped -> delivered`, and `paid/processing -> cancelled`) lock the `orders` row (`FOR UPDATE`), validate shipment carrier/AWB/HTTPS tracking link on `shipped`, record every mutation in `audit_log`, and send lifecycle notifications through `EmailSender`.
- **Restock policy on cancellation & refunds (`0011_refunds_credit_notes.sql`)**: Cancellation/refund actions keep `restock_items = FALSE` by default so staff consciously opt in when undamaged ready-size inventory returns to sellable stock (`product_variants.stock_qty`), strictly capped against original item quantities (`refund_line_items.restock_qty`) and never altering ready inventory for custom-size garments.
- **Full / partial refunds & consecutive FY credit notes**: Refunds (full or per-item partial, plus shipping refunds or post-delivery partial adjustments) remain decoupled from fulfilment so any captured payment can be refunded after delivery. Refunds always check `sum(refunds) <= captured_payment` and query Razorpay `fetch_payment_refunds` by `internal_refund_key` before retrying. Settled invoiced refunds issue immutable `credit_notes` (`credit_note_counters` allocating `{invoice_prefix}C{YY}{YY+1}/{00001}` `<= 16` chars in `Asia/Kolkata` FY); original `invoices` are never edited.
- **Webhook & refund failure visibility**: Studio Admin `/admin/orders` surfaces failed `webhook_events` and `refunds` with one-click idempotent retry actions.
- **Printable GST Tax Invoices**: `/orders/[id]/invoice` renders complete Seller, Buyer, Place of Supply, HSN, per-piece GST, and Credit Note details in a dedicated `@media print` document.

---

## Step 6 — Customer Returns (Defective/Torn Only), Private Evidence Photos & R2 Storage (2027-01-02)

### Accepted Decisions & Baseline
- **Return eligibility & window (`0012_returns.sql`)**: Customer returns cover **defective or torn garments only** (`reason_category IN ('defective', 'torn')`), eligible within **3 days after delivery** (`orders.status = 'delivered'` and `now() <= delivered_at + 3 days`), seeded in `store_return_settings` and adjustable in Studio Admin. Custom-tailored garments remain eligible if delivered defective or torn.
- **Evidence photos & private storage (`PrivateMediaStorage` trait)**: Customers must attach **1 to 5 photos** (`JPEG`, `PNG`, or `WebP`, verified by magic bytes, capped at `<= 10 MiB` and pixel limits, and stripped of EXIF/GPS metadata). Return photos are strictly private (never under `/media/*`) and served only through short-lived Cloudflare R2 signed URLs (`R2_MODE=r2` using presigned PUT with signed `Content-Type` + `Content-Length`, required in staging/production) or authenticated ownership/RBAC endpoints (`GET /api/v1/returns/{id}/photos/{photo_id}`) backed by `PRIVATE_MEDIA_ROOT` in local development.
- **Moderation, refunds, credit notes & manual restock**: Staff/Admin (`returns:moderate`) inspect photos and either reject with a reason or approve with an explicit ready-stock restock decision (unchecked by default; custom-size items never touch ready inventory), optional shipping refund on defective returns, Razorpay refund execution, and automatic GST Credit Note issuance.

---

## Pending Owner Decisions (Do Not Assume)

These items from `rabistha-core` and `rabistha-backend` require explicit owner confirmation (or CA/legal review) before implementing their corresponding vertical slices:

1. **Shipping (Production Go-Live)**: Confirm final dispatch `origin_pincode`, courier zone slabs, and free-shipping threshold in Studio Admin before launch.
2. **Legal & GST**: Finalize seller legal name, registered address, GSTIN, grievance officer contact, and written CA sign-off on ambiguous inclusive garment prices (`₹2,625.01–₹2,950.00`), custom surcharge GST treatment, and shipping GST treatment once shipping leaves `₹0`.
3. **Launch**: Target launch date and policy pages review.
