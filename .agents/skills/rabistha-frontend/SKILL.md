---
name: rabistha-frontend
description: Use for any SvelteKit, UI, design, animation, SEO, accessibility or web performance work in the Rabistha repository.
---

# Rabistha frontend (SvelteKit)
Follow `rabistha-core` first.

## Stack
SvelteKit with `adapter-node`, Svelte 5 (runes), TypeScript strict, Tailwind CSS, Bits UI or shadcn-svelte, Embla Carousel, GSAP only where CSS is not enough. Commit the lockfile.

## Layout
`src/lib/{api,components/ui,components/shop,components/admin,state,utils}`, `src/routes/(shop)`, `(account)`, `(checkout)`, `admin`.

## Data and security
- One typed API client generated from OpenAPI. No hand-written duplicate types.
- Server `load` calls the API on localhost; `handleFetch` forwards cookies and client IP only to that API.
- Never keep user data in module-level variables on the server: they are shared between visitors. Use `locals` and context.
- Tokens never reach JavaScript or localStorage. Secrets only in private env modules.
- No `{@html}` unless the content was sanitised on the server.
- Route guards are for experience only; the API enforces access. No caching of account, cart, checkout or admin pages.

## Design
- Premium and quiet: large photography, generous space, elegant serif headings with a clean sans body, restrained palette. Define tokens (colour, type, spacing, radius, motion) before building pages.
- Mobile first. Add to cart stays reachable. Grid and single view toggle on listings.
- Every data view has loading, empty, error and success states.

## Pages
Home (popular and new, carousel, infinite scroll with a "Load more" fallback and reachable footer), category listing (filters and sorting in the URL), product (gallery with zoom, colour and size, custom measurements, size guide, pincode check, care and material, related, reviews), cart, checkout, order tracking, account, wishlist, returns, journals, FAQ, About Rabistha, contact and grievance, policy pages, admin (dashboard, products, filters, orders, returns, users with blocking, reviews, content, shipping, tax, grievances).
WhatsApp expert button and Instagram, Facebook, X links.

## Motion
Animate transform and opacity, 200-400 ms; `animate:flip` for re-ordering; View Transitions as an enhancement. Respect `prefers-reduced-motion`. Carousels pause on touch, hover and focus and have a pause control. Brand loader only when a wait is real; otherwise skeletons.

## SEO
Server-render catalog pages; unique title and description; canonical URLs; editable slugs with 301 on change; sitemap; robots; Product and Breadcrumb structured data; Open Graph images. No indexing of account, checkout, admin or staging.

## Accessibility
WCAG 2.2 AA: keyboard use, visible focus, labels and error text, alt text, contrast, 44 px touch targets.

## Performance budget (mid-range phone, 4G)
LCP under 2.5 s, INP under 200 ms, CLS under 0.1. Responsive `srcset` with width and height, lazy load below the fold, preload only the hero. Load Razorpay only at checkout. Few fonts.

## Checkout
Show all charges before paying. Disable double submit and send an idempotency key. After Razorpay, show "confirming payment" until the server says paid; handle close, failure and retry.

## Tests
`svelte-check`, lint, build, unit tests for helpers, Playwright for signup, browse, cart, checkout in test mode and admin product creation. Check on a real phone.
