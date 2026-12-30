---
name: rabistha-core
description: Always use for any work in the Rabistha repository - project scope, working method, API contract, security, money, GST, payment, legal and release rules shared by backend and frontend.
---

# Rabistha core rules

## Project
Online store for premium women's clothing (handmade embroidery, linen, cotton): co-ord sets, suits, dresses, jumpsuits, ethnic, western, bridal co-ords. Prepaid only, no cash on delivery. India only at launch.
Server: OVHcloud VPS, 2 vCPU, 4 GB RAM, 40 GB disk, Ubuntu 24.04 LTS. Owner knows Java, Python, basic C++; new to Rust.
Use with `rabistha-backend` for API work and `rabistha-frontend` for web work.

## How you work
- One build step at a time, as vertical slices. Start each with a short plan and file list.
- Get explicit approval before: schema changes, auth, payment, GST, deletion of data, deployment.
- Small commits. Never commit secrets. Never touch production or live keys; the owner deploys and holds them.
- Check the official docs and the locked version before using a library API. If unsure, say so.
- Done means: format, lint, tests pass, and you report what is untested.
- Explain unfamiliar Rust or Svelte briefly.

## Repository
One repository: `backend/`, `web/`, `mobile/` (later, React Native with Expo), `deploy/`, `.github/workflows/`, `docs/`.
Keep `docs/decisions.md` with every decision the owner makes.

## Topology (same origin)
Cloudflare -> Caddy. `/api/*` -> Rust API on 127.0.0.1:8080. `/media/*` -> files on disk. Everything else -> SvelteKit (Node) on 127.0.0.1:3000. PostgreSQL on localhost only.

## API contract
- Prefix `/api/v1`, JSON, OpenAPI is the source of truth; TypeScript types are generated from it.
- Errors: `{"error":{"code","message","fields"}}`. No internal details.
- Cursor pagination with a maximum page size. Allow-listed filters and sorts.
- Money: integer paise. Time: UTC, shown in Asia/Kolkata.
- Changes within v1 are additive only, because installed apps update slowly.

## Sessions
- Opaque random session tokens (256-bit), stored only as a hash in PostgreSQL. No JWT.
- Web: `__Host-` cookie, `HttpOnly; Secure; SameSite=Lax`. Mobile: `Authorization: Bearer`, stored with Expo SecureStore.
- Idle and absolute expiry; new token on login; logout, password reset and blocking delete sessions.
- Cookie-authenticated unsafe requests must have a matching `Origin`. No state changes on GET.

## Security
- Server validates everything and decides price, discount, tax, shipping, stock and permission.
- Deny by default. Check permission on every admin endpoint and ownership on every user resource.
- Admin accounts need TOTP two-factor. First admin is created by a server command, never a public route.
- Generic responses for login, OTP and reset so accounts cannot be discovered.
- Never log passwords, OTPs, tokens, cookies or payment data. Audit log for admin actions.
- Security headers: CSP (allow only what Razorpay, Turnstile and our R2 upload and media origins need, in `connect-src` and `media-src`), HSTS, nosniff, frame protection, referrer policy.
- Run dependency audits in CI.

## Prices, GST and invoices
- Show prices inclusive of all taxes. Show shipping before payment (pincode check on product and cart).
- Discounts: the struck-through price is the lowest price in the previous 30 days. Keep price history. Never invent an original price.
- GST rates are data with effective dates. Garments: 5% up to Rs 2,500 per piece taxable value, 18% above.
- The tax service picks the rate from each piece's value after discounts and coupons. A tax-inclusive price from Rs 2,625.01 to Rs 2,950 is ambiguous: reject it in admin and at checkout (including discounted prices) until the CA gives a rule.
- Intra-state: CGST + SGST. Inter-state: IGST. Tax on shipping and custom work: ask the CA.
- Invoice numbers: consecutive, unique per financial year, max 16 characters, allocated inside the database transaction.
- Invoice: seller legal name, address, GSTIN, number, date, buyer and delivery details, place of supply, HSN, description, quantity, discount, taxable value, rate, tax amounts, total, signature. Returns create credit notes. Invoices are never edited.

## Legal and trust (owner confirms with a CA or lawyer)
From 1 January 2027 the amended e-commerce rules apply:
- Publish legal name, address, website details, customer care and grievance officer contacts.
- Grievance: acknowledge within 48 hours with a copy of the complaint, resolve within one month. Build a ticket record.
- Prior price rule above. Yearly dark-pattern self-audit and a displayed certificate.
- National Consumer Helpline convergence (registration and nodal officer): owner task.
Also:
- No fake scarcity, fake countdowns, pre-ticked boxes, hidden charges or forced sign-up to newsletter.
- Required product fields, publishing blocked without them: generic name, net quantity (pieces in a set), MRP, size, material, care, country of origin, manufacturer or packer name and address, consumer care contact, month and year of manufacture (lawyer to confirm the list).
- CERT-In: 180 days of logs and incident reporting within 6 hours.
- Privacy (DPDP): clear notice, consent for marketing, account data export and deletion, keep only what tax law requires.
- Policy pages: privacy, terms, shipping, returns and refunds, contact.

## Returns
Defective or torn items only. Customer uploads photos; admin approves or rejects with a reason; refund through Razorpay; credit note; manual restock decision. Return window: ask the owner.

## Release gate
Do not call the store production ready until all are true:
1. Tests for auth, permissions, money maths, last-item concurrency and webhooks pass.
2. Test-mode order, failure, late payment and refund run end to end on staging.
3. Restore from backup has been done once.
4. An experienced developer has reviewed auth and payment code.
5. CA has confirmed GST; legal pages and disclosures are live.

## Ask the owner, do not assume
Meaning of "single product (multiple colour)"; custom size price, measurements and lead time; return window; ship-from pincode and rates; GSTIN and legal name; launch date.
