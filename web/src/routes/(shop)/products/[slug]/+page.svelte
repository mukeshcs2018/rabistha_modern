<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import type { ApiSchemas } from '#lib/api/client.ts';
	import CustomSizeForm from '#lib/components/shop/CustomSizeForm.svelte';
	import PincodeChecker from '#lib/components/shop/PincodeChecker.svelte';
	import ProductGallery from '#lib/components/shop/ProductGallery.svelte';
	import SizeGuideModal from '#lib/components/shop/SizeGuideModal.svelte';
	import { buildJsonLdScriptTag, formatInrFromPaise, formatPageTitle } from '#lib/utils/format.ts';
	import { CUSTOM_LEAD_TIME_DAYS, findCustomBasePricePaise } from '#lib/utils/measurements.ts';
	import { readShippingFormState } from '#lib/utils/shipping.ts';
	import type { PageProps } from './$types';

	type SizeCode = ApiSchemas['SizeCodeDto'];

	let { data, form }: PageProps = $props();
	let selectedSizeState = $state<{
		scope: string;
		mode: 'standard' | 'custom';
		size: SizeCode | null;
	} | null>(null);
	let sizeGuideOpen = $state(false);
	let submittingBag = $state(false);
	let submittingWishlist = $state(false);

	let scopeKey = $derived(`${data.product.id}:${data.selectedColor.toLowerCase()}`);

	let colorVariants = $derived(
		data.product.variants.filter(
			(v) => v.color_name.toLowerCase() === data.selectedColor.toLowerCase()
		)
	);

	let currentSelection = $derived.by(() => {
		if (selectedSizeState && selectedSizeState.scope === scopeKey) {
			return selectedSizeState;
		}
		const fallbackVariant = colorVariants.find((v) => v.in_stock) ?? colorVariants[0] ?? null;
		return {
			scope: scopeKey,
			mode: 'standard' as const,
			size: fallbackVariant?.size_code ?? null
		};
	});

	let activeVariant = $derived.by(() => {
		if (currentSelection.mode === 'standard' && currentSelection.size) {
			const matched = colorVariants.find((v) => v.size_code === currentSelection.size);
			if (matched) return matched;
		}
		return colorVariants.find((v) => v.in_stock) ?? colorVariants[0] ?? null;
	});

	let customBasePricePaise = $derived(
		findCustomBasePricePaise(colorVariants) ?? activeVariant?.price_paise ?? 0
	);

	let activeSwatch = $derived(
		data.product.colors.find(
			(c) => c.color_name.toLowerCase() === data.selectedColor.toLowerCase()
		) ??
			data.product.colors[0] ??
			null
	);

	let showCompareAt = $derived(
		currentSelection.mode === 'standard' &&
			activeVariant != null &&
			activeVariant.compare_at_price_paise != null &&
			activeVariant.compare_at_price_paise > activeVariant.price_paise
	);

	let showMrp = $derived(
		activeVariant != null &&
			activeVariant.mrp_paise >
				(currentSelection.mode === 'custom' ? customBasePricePaise : activeVariant.price_paise)
	);

	let wishlisted = $derived(
		form && form.action === 'toggleWishlist' && 'isWishlisted' in form
			? Boolean(form.isWishlisted)
			: data.isWishlisted
	);

	let heroMedia = $derived.by(() => {
		const target = data.selectedColor.trim().toLowerCase();
		return (
			data.product.media.find((m) => m.color_name?.toLowerCase() === target) ??
			data.product.media[0] ??
			null
		);
	});

	let heroOgImageUrl = $derived(
		heroMedia ? new URL(heroMedia.og_url, data.canonicalUrl).toString() : null
	);

	let bagFieldErrors = $derived(
		form && form.action === 'addToBag' && 'fields' in form ? form.fields : null
	);
	let shippingState = $derived(readShippingFormState(form));

	const handleBagSubmit: SubmitFunction = () => {
		submittingBag = true;
		return async ({ update }) => {
			submittingBag = false;
			await update({ reset: false });
		};
	};

	const handleWishlistSubmit: SubmitFunction = () => {
		submittingWishlist = true;
		return async ({ update }) => {
			submittingWishlist = false;
			await update();
		};
	};

	let structuredDataHtml = $derived.by(() => {
		const pricePaise = activeVariant?.price_paise ?? data.product.variants[0]?.price_paise ?? 0;
		const anyInStock =
			data.product.allow_custom_size || data.product.variants.some((v) => v.in_stock);
		const schemaImages = data.product.media
			.slice(0, 6)
			.map((m) => new URL(m.lg_url, data.canonicalUrl).toString());

		return buildJsonLdScriptTag({
			'@context': 'https://schema.org',
			'@graph': [
				{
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
							name: data.product.category.name,
							item: new URL(
								`/collections/${data.product.category.slug}`,
								data.canonicalUrl
							).toString()
						},
						{
							'@type': 'ListItem',
							position: 3,
							name: data.product.title,
							item: data.canonicalUrl
						}
					]
				},
				{
					'@type': 'Product',
					name: data.product.title,
					description: data.product.description || data.product.subtitle || data.product.title,
					category: data.product.category.name,
					material: data.product.material,
					color: data.selectedColor || undefined,
					sku: activeVariant?.sku ?? undefined,
					...(schemaImages.length > 0 ? { image: schemaImages } : {}),
					offers: {
						'@type': 'Offer',
						url: data.canonicalUrl,
						priceCurrency: 'INR',
						price: (pricePaise / 100).toFixed(2),
						availability: anyInStock
							? 'https://schema.org/InStock'
							: 'https://schema.org/OutOfStock'
					}
				}
			]
		});
	});
</script>

<svelte:head>
	<title>{formatPageTitle(data.product.title)}</title>
	<meta
		name="description"
		content={data.product.subtitle || data.product.description || data.product.title}
	/>
	<link rel="canonical" href={data.canonicalUrl} />
	<meta property="og:title" content={formatPageTitle(data.product.title)} />
	<meta
		property="og:description"
		content={data.product.subtitle || data.product.description || data.product.title}
	/>
	<meta property="og:type" content="product" />
	<meta property="og:url" content={data.canonicalUrl} />
	{#if heroMedia && heroOgImageUrl}
		<meta property="og:image" content={heroOgImageUrl} />
		<meta property="og:image:width" content="1200" />
		<meta property="og:image:height" content="630" />
		<link
			rel="preload"
			as="image"
			imagesrcset={`${heroMedia.sm_url} 400w, ${heroMedia.md_url} 800w, ${heroMedia.lg_url} 1400w`}
			imagesizes="(max-width: 1023px) 100vw, 50vw"
		/>
	{/if}
	<!-- eslint-disable-next-line svelte/no-at-html-tags -->
	{@html structuredDataHtml}
</svelte:head>

<section class="mx-auto max-w-6xl space-y-10 px-6 py-12 sm:px-8">
	<nav aria-label="Breadcrumb" class="text-xs tracking-wider text-muted uppercase">
		<ol class="flex flex-wrap items-center gap-2">
			<li>
				<a href={resolve('/(shop)')} class="inline-flex min-h-11 items-center hover:text-ink">
					Home
				</a>
			</li>
			<li aria-hidden="true">/</li>
			<li>
				<a
					href={resolve('/(shop)/collections/[slug]', { slug: data.product.category.slug })}
					class="inline-flex min-h-11 items-center hover:text-ink"
				>
					{data.product.category.name}
				</a>
			</li>
			<li aria-hidden="true">/</li>
			<li class="text-ink">{data.product.title}</li>
		</ol>
	</nav>

	<div class="grid gap-10 lg:grid-cols-[1.05fr_1fr] lg:items-start">
		<ProductGallery
			media={data.product.media}
			selectedColor={data.selectedColor}
			productTitle={data.product.title}
			categoryName={data.product.category.name}
			colorHex={activeSwatch?.color_hex}
		/>

		<div class="space-y-8">
			<div class="space-y-3 border-b border-stone pb-6">
				<div class="flex items-start justify-between gap-4">
					<p class="text-xs tracking-[0.2em] text-terracotta uppercase">
						{data.product.category.name}
					</p>

					<form method="POST" action="?/toggleWishlist" {@attach enhance(handleWishlistSubmit)}>
						<input type="hidden" name="product_id" value={data.product.id} />
						<input type="hidden" name="preferred_variant_id" value={activeVariant?.id ?? ''} />
						<input type="hidden" name="currently_saved" value={wishlisted ? 'true' : 'false'} />
						<button
							type="submit"
							disabled={submittingWishlist}
							aria-pressed={wishlisted}
							class={`inline-flex min-h-11 items-center gap-2 rounded-sm border px-3.5 text-xs tracking-wider uppercase transition-colors duration-150 ${
								wishlisted
									? 'border-terracotta bg-terracotta/10 font-medium text-terracotta-deep'
									: 'border-stone bg-ivory text-ink hover:border-ink'
							}`}
						>
							<span aria-hidden="true">{wishlisted ? '♥' : '♡'}</span>
							<span>{wishlisted ? 'Saved' : 'Wishlist'}</span>
						</button>
					</form>
				</div>

				<h1 class="font-serif text-3xl leading-tight tracking-tight text-ink sm:text-4xl">
					{data.product.title}
				</h1>
				{#if data.product.subtitle}
					<p class="text-base text-muted">{data.product.subtitle}</p>
				{/if}

				{#if activeVariant}
					<div class="flex flex-wrap items-baseline gap-3 pt-2">
						<span class="text-2xl font-medium text-ink">
							{formatInrFromPaise(
								currentSelection.mode === 'custom'
									? customBasePricePaise
									: activeVariant.price_paise
							)}
						</span>
						{#if currentSelection.mode === 'custom'}
							<span class="text-xs text-muted">(S–XL base price; +15% above XL)</span>
						{:else if showCompareAt && activeVariant.compare_at_price_paise != null}
							<span class="text-sm text-muted line-through">
								{formatInrFromPaise(activeVariant.compare_at_price_paise)}
							</span>
						{/if}
						{#if showMrp}
							<span class="text-xs text-muted">
								MRP {formatInrFromPaise(activeVariant.mrp_paise)} (incl. of all taxes)
							</span>
						{:else}
							<span class="text-xs text-muted">Inclusive of all taxes</span>
						{/if}
					</div>
				{/if}
			</div>

			{#if data.product.colors.length > 0}
				<div class="space-y-3">
					<p class="text-xs tracking-wider text-muted uppercase">
						Colourway: <span class="font-medium text-ink">{data.selectedColor}</span>
					</p>
					<div class="flex flex-wrap gap-3">
						{#each data.product.colors as swatch (swatch.color_name)}
							<form
								method="GET"
								action={resolve('/(shop)/products/[slug]', { slug: data.product.slug })}
								data-sveltekit-noscroll
							>
								<input type="hidden" name="color" value={swatch.color_name} />
								<button
									type="submit"
									aria-pressed={swatch.color_name.toLowerCase() ===
										data.selectedColor.toLowerCase()}
									class={`inline-flex min-h-11 items-center gap-2.5 rounded-sm border px-3.5 text-sm transition-colors duration-150 ${
										swatch.color_name.toLowerCase() === data.selectedColor.toLowerCase()
											? 'border-ink bg-linen font-medium text-ink'
											: 'border-stone bg-ivory text-muted hover:border-ink hover:text-ink'
									}`}
								>
									<span
										class="inline-block h-4 w-4 rounded-full border border-stone"
										style:background-color={swatch.color_hex}
									></span>
									<span>{swatch.color_name}</span>
								</button>
							</form>
						{/each}
					</div>
				</div>
			{/if}

			{#if colorVariants.length > 0}
				<div class="space-y-3">
					<div class="flex flex-wrap items-center justify-between gap-3">
						<p class="text-xs tracking-wider text-muted uppercase">
							Select size
							{#if currentSelection.mode === 'custom'}
								<span class="font-medium text-ink"> &bull; Custom Size</span>
							{:else if activeVariant}
								<span class="font-medium text-ink"> &bull; {activeVariant.size_code}</span>
							{/if}
						</p>
						<button
							type="button"
							onclick={() => (sizeGuideOpen = true)}
							class="inline-flex min-h-11 items-center text-xs tracking-wider text-ink uppercase underline underline-offset-4 hover:text-terracotta-deep"
						>
							Size guide
						</button>
					</div>

					<div class="flex flex-wrap gap-2.5">
						{#each colorVariants as variant (variant.id)}
							<button
								type="button"
								aria-pressed={currentSelection.mode === 'standard' &&
									activeVariant?.id === variant.id}
								onclick={() =>
									(selectedSizeState = {
										scope: scopeKey,
										mode: 'standard',
										size: variant.size_code
									})}
								class={`inline-flex min-h-11 min-w-12 items-center justify-center rounded-sm border px-3.5 text-sm transition-colors duration-150 ${
									currentSelection.mode === 'standard' && activeVariant?.id === variant.id
										? 'border-ink bg-ink font-medium text-ivory'
										: variant.in_stock
											? 'border-stone bg-ivory text-ink hover:border-ink'
											: 'border-stone/70 bg-linen/50 text-muted line-through'
								}`}
							>
								{variant.size_code}
							</button>
						{/each}

						{#if data.product.allow_custom_size}
							<button
								type="button"
								aria-pressed={currentSelection.mode === 'custom'}
								onclick={() =>
									(selectedSizeState = {
										scope: scopeKey,
										mode: 'custom',
										size: null
									})}
								class={`inline-flex min-h-11 items-center justify-center rounded-sm border px-4 text-sm transition-colors duration-150 ${
									currentSelection.mode === 'custom'
										? 'border-ink bg-ink font-medium text-ivory'
										: 'border-terracotta/50 bg-ivory text-terracotta-deep hover:border-ink'
								}`}
							>
								Custom Size
							</button>
						{/if}
					</div>

					{#if currentSelection.mode === 'custom'}
						<p class="text-xs text-muted">
							Made to your measurements &bull; Allow {CUSTOM_LEAD_TIME_DAYS.min}&ndash;{CUSTOM_LEAD_TIME_DAYS.max}
							extra business days
						</p>
					{:else if activeVariant}
						<p class="text-xs text-muted">
							SKU: <code>{activeVariant.sku}</code> &bull;
							{activeVariant.in_stock
								? `In stock (${activeVariant.available_qty} available)`
								: 'Currently out of stock'}
						</p>
					{/if}
				</div>
			{/if}

			<form method="POST" action="?/addToBag" {@attach enhance(handleBagSubmit)} class="space-y-5">
				<input type="hidden" name="variant_id" value={activeVariant?.id ?? ''} />
				<input type="hidden" name="quantity" value="1" />
				<input type="hidden" name="size_mode" value={currentSelection.mode} />

				{#if currentSelection.mode === 'custom' && data.product.allow_custom_size}
					<CustomSizeForm
						basePricePaise={customBasePricePaise}
						profiles={data.measurementProfiles}
						fieldErrors={bagFieldErrors}
					/>
				{/if}

				{#if form && 'message' in form && form.message}
					<div
						role="alert"
						class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
					>
						{form.message}
					</div>
				{/if}

				{#if form && 'successMessage' in form && form.successMessage}
					<div
						role="status"
						class="flex flex-wrap items-center justify-between gap-3 rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink"
					>
						<span>{form.successMessage}</span>
						{#if form.action === 'addToBag'}
							<a
								href={resolve('/(shop)/cart')}
								class="inline-flex min-h-11 items-center font-medium text-ink underline underline-offset-4 hover:text-terracotta-deep"
							>
								View Shopping Bag &rarr;
							</a>
						{/if}
					</div>
				{/if}

				<button
					type="submit"
					disabled={submittingBag ||
						!activeVariant ||
						(currentSelection.mode === 'standard' && !activeVariant.in_stock)}
					class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-6 py-3 text-sm font-medium tracking-wider text-ivory uppercase transition-colors duration-200 hover:bg-terracotta-deep disabled:cursor-not-allowed disabled:opacity-55"
				>
					{#if submittingBag}
						Adding to bag...
					{:else if currentSelection.mode === 'custom'}
						Add Custom-Size Garment to Bag
					{:else if activeVariant && !activeVariant.in_stock}
						Out of Stock
					{:else}
						Add to Bag
					{/if}
				</button>
			</form>

			<PincodeChecker
				variantId={activeVariant?.id ?? data.product.variants[0]?.id ?? null}
				isCustomSize={currentSelection.mode === 'custom'}
				formState={shippingState}
			/>

			{#if data.product.description || data.product.fabric || data.product.embroidery}
				<div class="space-y-4 border-t border-stone pt-6">
					<h2 class="font-serif text-xl text-ink">Craft &amp; Garment Notes</h2>
					{#if data.product.description}
						<p class="text-sm leading-relaxed whitespace-pre-line text-muted">
							{data.product.description}
						</p>
					{/if}
					<dl class="grid gap-3 text-sm sm:grid-cols-2">
						{#if data.product.fabric}
							<div>
								<dt class="text-xs tracking-wider text-muted uppercase">Fabric</dt>
								<dd class="mt-0.5 text-ink">{data.product.fabric}</dd>
							</div>
						{/if}
						{#if data.product.embroidery}
							<div>
								<dt class="text-xs tracking-wider text-muted uppercase">Embroidery &amp; Craft</dt>
								<dd class="mt-0.5 text-ink">{data.product.embroidery}</dd>
							</div>
						{/if}
					</dl>
				</div>
			{/if}

			<div class="space-y-4 border-t border-stone pt-6">
				<h2 class="font-serif text-xl text-ink">Product Specifications &amp; Disclosures</h2>
				<dl class="grid gap-4 text-sm sm:grid-cols-2">
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">Generic Name</dt>
						<dd class="mt-0.5 text-ink">{data.product.generic_name}</dd>
					</div>
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">Net Quantity</dt>
						<dd class="mt-0.5 text-ink">{data.product.net_quantity} N</dd>
					</div>
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">Material Composition</dt>
						<dd class="mt-0.5 text-ink">{data.product.material}</dd>
					</div>
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">Care Instructions</dt>
						<dd class="mt-0.5 text-ink">{data.product.care_instructions}</dd>
					</div>
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">Country of Origin</dt>
						<dd class="mt-0.5 text-ink">{data.product.country_of_origin}</dd>
					</div>
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">
							Month &amp; Year of Manufacture
						</dt>
						<dd class="mt-0.5 text-ink">{data.product.manufacture_month_year}</dd>
					</div>
					<div class="sm:col-span-2">
						<dt class="text-xs tracking-wider text-muted uppercase">
							Manufactured &amp; Packed By
						</dt>
						<dd class="mt-0.5 text-ink">{data.product.manufacturer_details}</dd>
					</div>
					<div class="sm:col-span-2">
						<dt class="text-xs tracking-wider text-muted uppercase">Consumer Care</dt>
						<dd class="mt-0.5 text-ink">{data.product.consumer_care_contact}</dd>
					</div>
					{#if data.product.hsn_code}
						<div>
							<dt class="text-xs tracking-wider text-muted uppercase">HSN Code</dt>
							<dd class="mt-0.5 text-ink">{data.product.hsn_code}</dd>
						</div>
					{/if}
				</dl>
			</div>
		</div>
	</div>
</section>

<SizeGuideModal
	open={sizeGuideOpen}
	allowCustomSize={data.product.allow_custom_size}
	onClose={() => (sizeGuideOpen = false)}
/>
