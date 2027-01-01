<script lang="ts">
	import { SvelteURLSearchParams } from 'svelte/reactivity';
	import { resolve } from '$app/paths';
	import type { ApiSchemas } from '#lib/api/client.ts';
	import ProductCard from '#lib/components/shop/ProductCard.svelte';
	import { buildJsonLdScriptTag, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	type PublicProductSummary = ApiSchemas['PublicProductSummaryDto'];

	let { data }: PageProps = $props();
	let singleColumnMobile = $state(false);
	let loadingMore = $state(false);
	let loadMoreError = $state<string | null>(null);

	let paginationState = $state<{
		key: string;
		items: PublicProductSummary[];
		nextCursor: string | null;
	}>({
		key: '',
		items: [],
		nextCursor: null
	});

	let displayedProducts = $derived(
		paginationState.key === data.filterKey
			? [...data.products, ...paginationState.items]
			: data.products
	);
	let activeNextCursor = $derived(
		paginationState.key === data.filterKey ? paginationState.nextCursor : data.nextCursor
	);

	let breadcrumbJsonLd = $derived(
		buildJsonLdScriptTag({
			'@context': 'https://schema.org',
			'@type': 'BreadcrumbList',
			itemListElement: [
				{
					'@type': 'ListItem',
					position: 1,
					name: 'Home',
					item: new URL('/', data.canonicalUrl).toString()
				},
				{
					'@type': 'ListItem',
					position: 2,
					name: data.category.name,
					item: data.canonicalUrl
				}
			]
		})
	);

	async function loadMore() {
		if (!activeNextCursor || loadingMore) return;
		loadingMore = true;
		loadMoreError = null;
		const scopeKey = data.filterKey;

		try {
			const qs = new SvelteURLSearchParams();
			qs.set('cursor', activeNextCursor);
			qs.set('sort', data.filters.sort);
			if (data.filters.q) qs.set('q', data.filters.q);
			if (data.filters.color) qs.set('color', data.filters.color);
			if (data.filters.size) qs.set('size', data.filters.size);

			const endpoint = resolve('/(shop)/collections/[slug]/more', { slug: data.category.slug });
			const res = await fetch(`${endpoint}?${qs.toString()}`);
			if (!res.ok) {
				loadMoreError = 'Unable to load more pieces right now.';
				return;
			}
			const payload = (await res.json()) as {
				products: PublicProductSummary[];
				next_cursor: string | null;
			};

			const prevItems = paginationState.key === scopeKey ? paginationState.items : [];
			paginationState = {
				key: scopeKey,
				items: [...prevItems, ...payload.products],
				nextCursor: payload.next_cursor ?? null
			};
		} catch {
			loadMoreError = 'Unable to load more pieces right now.';
		} finally {
			loadingMore = false;
		}
	}
</script>

<svelte:head>
	<title>{formatPageTitle(data.category.name)}</title>
	<meta
		name="description"
		content={data.category.description || `Explore Rabistha ${data.category.name}.`}
	/>
	<link rel="canonical" href={data.canonicalUrl} />
	<meta property="og:title" content={formatPageTitle(data.category.name)} />
	<meta
		property="og:description"
		content={data.category.description || `Explore Rabistha ${data.category.name}.`}
	/>
	<meta property="og:type" content="website" />
	<meta property="og:url" content={data.canonicalUrl} />
	<!-- eslint-disable-next-line svelte/no-at-html-tags -->
	{@html breadcrumbJsonLd}
</svelte:head>

<section class="mx-auto max-w-6xl space-y-8 px-6 py-12 sm:px-8">
	<nav aria-label="Breadcrumb" class="text-xs tracking-wider text-muted uppercase">
		<ol class="flex flex-wrap items-center gap-2">
			<li>
				<a href={resolve('/(shop)')} class="inline-flex min-h-11 items-center hover:text-ink">
					Home
				</a>
			</li>
			<li aria-hidden="true">/</li>
			<li class="text-ink">{data.category.name}</li>
		</ol>
	</nav>

	<div class="flex flex-col gap-4 sm:flex-row sm:items-end sm:justify-between">
		<div class="max-w-2xl space-y-2">
			<h1 class="font-serif text-3xl tracking-tight text-ink sm:text-4xl">
				{data.category.name}
			</h1>
			{#if data.category.description}
				<p class="text-sm leading-relaxed text-muted sm:text-base">
					{data.category.description}
				</p>
			{/if}
		</div>

		<button
			type="button"
			aria-pressed={singleColumnMobile}
			onclick={() => (singleColumnMobile = !singleColumnMobile)}
			class="inline-flex min-h-11 items-center self-start rounded-sm border border-stone bg-linen/60 px-4 text-xs tracking-wider text-ink uppercase sm:hidden"
		>
			{singleColumnMobile ? 'Switch to 2-column grid' : 'Switch to 1-column view'}
		</button>
	</div>

	<form
		method="GET"
		action={resolve('/(shop)/collections/[slug]', { slug: data.category.slug })}
		class="grid gap-4 rounded-md border border-stone bg-linen/50 p-5 sm:grid-cols-2 lg:grid-cols-[1.4fr_1fr_0.9fr_1fr_auto]"
	>
		<div class="space-y-1.5">
			<label for="collection-q" class="block text-xs tracking-wider text-muted uppercase">
				Search
			</label>
			<input
				id="collection-q"
				name="q"
				type="search"
				value={data.filters.q}
				placeholder="Linen, embroidered, ivory..."
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
			/>
		</div>

		<div class="space-y-1.5">
			<label for="collection-color" class="block text-xs tracking-wider text-muted uppercase">
				Colour
			</label>
			<input
				id="collection-color"
				name="color"
				type="text"
				value={data.filters.color}
				placeholder="Ivory, Terracotta..."
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
			/>
		</div>

		<div class="space-y-1.5">
			<label for="collection-size" class="block text-xs tracking-wider text-muted uppercase">
				Size
			</label>
			<select
				id="collection-size"
				name="size"
				value={data.filters.size}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
			>
				<option value="">All sizes</option>
				<option value="XS">XS</option>
				<option value="S">S</option>
				<option value="M">M</option>
				<option value="L">L</option>
				<option value="XL">XL</option>
				<option value="XXL">XXL</option>
				<option value="FREE">FREE</option>
			</select>
		</div>

		<div class="space-y-1.5">
			<label for="collection-sort" class="block text-xs tracking-wider text-muted uppercase">
				Sort
			</label>
			<select
				id="collection-sort"
				name="sort"
				value={data.filters.sort}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
			>
				<option value="featured">Featured</option>
				<option value="newest">Newest first</option>
				<option value="price_asc">Price: Low to High</option>
				<option value="price_desc">Price: High to Low</option>
			</select>
		</div>

		<div class="flex items-end gap-2">
			<button
				type="submit"
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep"
			>
				Apply
			</button>
			<a
				href={resolve('/(shop)/collections/[slug]', { slug: data.category.slug })}
				class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs text-muted hover:border-ink hover:text-ink"
			>
				Clear
			</a>
		</div>
	</form>

	{#if data.loadError}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{data.loadError}
		</div>
	{/if}

	{#if displayedProducts.length === 0}
		<div class="rounded-md border border-stone bg-linen/40 p-8 text-sm text-muted">
			No published pieces in {data.category.name} matched your current filters.
		</div>
	{:else}
		<div
			class={`grid gap-6 sm:grid-cols-2 lg:grid-cols-3 ${
				singleColumnMobile ? 'grid-cols-1' : 'grid-cols-2'
			}`}
		>
			{#each displayedProducts as product (product.id)}
				<ProductCard {product} />
			{/each}
		</div>
	{/if}

	{#if loadMoreError}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{loadMoreError}
		</div>
	{/if}

	{#if activeNextCursor}
		<div class="flex flex-wrap items-center gap-4 pt-4">
			<button
				type="button"
				disabled={loadingMore}
				onclick={loadMore}
				class="inline-flex min-h-11 items-center rounded-sm border border-ink px-6 text-sm font-medium text-ink transition-colors duration-200 hover:bg-ink hover:text-ivory disabled:opacity-50"
			>
				{loadingMore ? 'Loading more...' : 'Load more'}
			</button>

			<noscript>
				<form
					method="GET"
					action={resolve('/(shop)/collections/[slug]', { slug: data.category.slug })}
				>
					{#if data.filters.q}
						<input type="hidden" name="q" value={data.filters.q} />
					{/if}
					{#if data.filters.color}
						<input type="hidden" name="color" value={data.filters.color} />
					{/if}
					{#if data.filters.size}
						<input type="hidden" name="size" value={data.filters.size} />
					{/if}
					<input type="hidden" name="sort" value={data.filters.sort} />
					<input type="hidden" name="cursor" value={activeNextCursor} />
					<button
						type="submit"
						class="inline-flex min-h-11 items-center rounded-sm border border-ink px-6 text-sm font-medium text-ink"
					>
						Next page
					</button>
				</form>
			</noscript>
		</div>
	{/if}
</section>
