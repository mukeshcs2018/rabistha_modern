<script lang="ts">
	import { resolve } from '$app/paths';
	import ProductCard from '#lib/components/shop/ProductCard.svelte';
	import { buildJsonLdScriptTag, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();

	let websiteJsonLd = $derived(
		buildJsonLdScriptTag({
			'@context': 'https://schema.org',
			'@type': 'Organization',
			name: 'Rabistha',
			url: data.canonicalUrl,
			description: 'Handcrafted linen, cotton, and hand-embroidered women silhouettes.'
		})
	);
</script>

<svelte:head>
	<title>{formatPageTitle()}</title>
	<meta
		name="description"
		content="Handcrafted linen, breathable cotton, and delicate hand embroidery. Quiet luxury co-ord sets, suits, dresses, and bridal co-ords crafted for lasting wear."
	/>
	<link rel="canonical" href={data.canonicalUrl} />
	<meta property="og:title" content="Rabistha — Handcrafted Linen, Cotton & Embroidery" />
	<meta
		property="og:description"
		content="Handcrafted linen, cotton, and delicate hand embroidery. Co-ord sets, suits, dresses, and bridal co-ords."
	/>
	<meta property="og:type" content="website" />
	<meta property="og:url" content={data.canonicalUrl} />
	<!-- eslint-disable-next-line svelte/no-at-html-tags -->
	{@html websiteJsonLd}
</svelte:head>

<section class="mx-auto max-w-6xl px-6 py-16 sm:px-8 sm:py-24">
	<div class="max-w-2xl space-y-6">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">
			Crafted in breathable natural fibres
		</p>
		<h1 class="font-serif text-4xl leading-tight tracking-tight text-ink sm:text-5xl">
			Handcrafted linen, cotton, and embroidery — made to keep.
		</h1>
		<p class="text-base leading-relaxed text-muted sm:text-lg">
			Small-batch women&apos;s wear tailored with honest seams, serene proportions, and lasting
			detail.
		</p>
		<div class="flex flex-wrap items-center gap-4 pt-2">
			<a
				href="#collections"
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 py-2.5 text-sm font-medium text-ivory transition-colors duration-200 hover:bg-terracotta-deep"
			>
				Explore collections
			</a>
			{#if data.categories[0]}
				<a
					href={resolve('/(shop)/collections/[slug]', { slug: data.categories[0].slug })}
					class="inline-flex min-h-11 items-center rounded-sm border border-ink px-6 py-2.5 text-sm font-medium text-ink transition-colors duration-200 hover:bg-linen"
				>
					Shop {data.categories[0].name}
				</a>
			{/if}
		</div>
	</div>
</section>

{#if data.loadError}
	<section class="mx-auto max-w-6xl px-6 pb-8 sm:px-8">
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{data.loadError}
		</div>
	</section>
{/if}

<section id="collections" class="border-t border-stone bg-linen/50">
	<div class="mx-auto max-w-6xl space-y-8 px-6 py-16 sm:px-8">
		<div class="space-y-2">
			<p class="text-xs tracking-[0.2em] text-terracotta uppercase">Collections</p>
			<h2 class="font-serif text-2xl tracking-tight text-ink sm:text-3xl">
				Designed across four silhouettes
			</h2>
		</div>

		{#if data.categories.length === 0}
			<p class="rounded-md border border-stone bg-ivory p-6 text-sm text-muted">
				Collections will appear here once published.
			</p>
		{:else}
			<div class="grid gap-6 sm:grid-cols-2 lg:grid-cols-4">
				{#each data.categories as cat (cat.id)}
					<a
						href={resolve('/(shop)/collections/[slug]', { slug: cat.slug })}
						class="group flex flex-col justify-between rounded-md border border-stone bg-ivory p-6 transition-colors duration-200 hover:border-ink"
					>
						<div class="space-y-2">
							<h3 class="font-serif text-xl text-ink group-hover:text-terracotta-deep">
								{cat.name}
							</h3>
							{#if cat.description}
								<p class="text-sm leading-relaxed text-muted">{cat.description}</p>
							{/if}
						</div>
						<span
							class="mt-6 inline-flex min-h-11 items-center text-xs font-medium tracking-wider text-ink uppercase"
						>
							View pieces &rarr;
						</span>
					</a>
				{/each}
			</div>
		{/if}
	</div>
</section>

{#if data.featuredProducts.length > 0}
	<section class="mx-auto max-w-6xl space-y-8 px-6 py-16 sm:px-8">
		<div class="space-y-2">
			<p class="text-xs tracking-[0.2em] text-terracotta uppercase">Atelier Edit</p>
			<h2 class="font-serif text-2xl tracking-tight text-ink sm:text-3xl">Featured Pieces</h2>
		</div>

		<div class="grid gap-6 sm:grid-cols-2 lg:grid-cols-4">
			{#each data.featuredProducts as product (product.id)}
				<ProductCard {product} />
			{/each}
		</div>
	</section>
{/if}

<section class="border-t border-stone">
	<div class="mx-auto max-w-6xl space-y-8 px-6 py-16 sm:px-8">
		<div class="space-y-2">
			<p class="text-xs tracking-[0.2em] text-terracotta uppercase">Latest</p>
			<h2 class="font-serif text-2xl tracking-tight text-ink sm:text-3xl">New Arrivals</h2>
		</div>

		{#if data.newestProducts.length === 0}
			<p class="rounded-md border border-stone bg-linen/40 p-6 text-sm text-muted">
				New handcrafted pieces are being catalogued in Studio Admin and will appear here shortly.
			</p>
		{:else}
			<div class="grid gap-6 sm:grid-cols-2 lg:grid-cols-4">
				{#each data.newestProducts as product (product.id)}
					<ProductCard {product} />
				{/each}
			</div>
		{/if}
	</div>
</section>
