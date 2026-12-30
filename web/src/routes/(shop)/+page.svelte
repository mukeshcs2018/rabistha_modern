<script lang="ts">
	import { formatPageTitle } from '#lib/utils/format.ts';
</script>

<svelte:head>
	<title>{formatPageTitle()}</title>
	<meta
		name="description"
		content="Rabistha — timeless women's garments in handmade embroidery, breathable linen, and pure cotton."
	/>
</svelte:head>

<section class="mx-auto max-w-5xl px-6 py-16 sm:px-8 sm:py-24">
	<div class="grid gap-12 lg:grid-cols-[1.2fr_0.8fr] lg:items-end">
		<div class="space-y-6">
			<p class="text-xs tracking-[0.24em] text-terracotta uppercase">
				Handcrafted in small batches
			</p>
			<h1 class="font-serif text-4xl leading-[1.12] tracking-tight sm:text-5xl">
				Quiet silhouettes in hand-embroidered linen &amp; cotton.
			</h1>
			<p class="max-w-xl text-base leading-relaxed text-muted sm:text-lg">
				Co-ord sets, suits, dresses, jumpsuits, and bridal co-ords crafted for ease and longevity.
				Our new digital storefront is currently being prepared.
			</p>
		</div>

		<aside
			aria-label="Storefront preparation note"
			class="rounded-md border border-stone bg-linen/70 p-6 sm:p-8"
		>
			<h2 class="font-serif text-lg">Opening soon</h2>
			<p class="mt-3 text-sm leading-relaxed text-muted">
				Collections, sizing guides, and nationwide delivery estimates will appear here once the
				catalogue goes live.
			</p>
			<dl class="mt-6 space-y-3 border-t border-stone pt-5 text-xs tracking-wide text-muted">
				<div class="flex justify-between gap-4">
					<dt class="uppercase">Materials</dt>
					<dd class="text-ink">Linen &amp; fine cotton</dd>
				</div>
				<div class="flex justify-between gap-4">
					<dt class="uppercase">Craft</dt>
					<dd class="text-ink">Handmade embroidery</dd>
				</div>
				<div class="flex justify-between gap-4">
					<dt class="uppercase">Shipping</dt>
					<dd class="text-ink">Across India</dd>
				</div>
			</dl>
		</aside>
	</div>
</section>
