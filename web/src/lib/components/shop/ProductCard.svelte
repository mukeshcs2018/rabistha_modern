<script lang="ts">
	import { resolve } from '$app/paths';
	import type { ApiSchemas } from '#lib/api/client.ts';
	import { formatInrFromPaise } from '#lib/utils/format.ts';

	interface Props {
		product: ApiSchemas['PublicProductSummaryDto'];
	}

	let { product }: Props = $props();

	let showCompareAt = $derived(
		product.compare_at_price_paise != null &&
			product.compare_at_price_paise > product.min_price_paise
	);
	let showMrp = $derived(product.mrp_paise > product.min_price_paise);
</script>

<article
	class="group relative flex flex-col justify-between rounded-md border border-stone bg-ivory p-4 transition-colors duration-200 hover:border-ink"
>
	<div>
		<div
			class="relative flex aspect-[3/4] flex-col justify-between overflow-hidden rounded-sm border border-stone/80 bg-linen"
		>
			{#if product.primary_image}
				<img
					src={product.primary_image.md_url}
					srcset={`${product.primary_image.sm_url} 400w, ${product.primary_image.md_url} 800w, ${product.primary_image.lg_url} 1400w`}
					sizes="(max-width: 639px) 50vw, (max-width: 1023px) 33vw, 25vw"
					width={product.primary_image.width}
					height={product.primary_image.height}
					alt={product.primary_image.alt_text || product.title}
					loading="lazy"
					decoding="async"
					class="absolute inset-0 h-full w-full object-cover transition-transform duration-300 group-hover:scale-[1.02]"
				/>
			{/if}

			<div class="relative z-10 flex items-start justify-between gap-2 p-3">
				<span
					class="rounded-sm bg-ivory/85 px-2 py-0.5 text-[11px] tracking-[0.18em] text-muted uppercase backdrop-blur-xs"
				>
					{product.category_name}
				</span>
				{#if !product.in_stock}
					<span
						class="rounded-sm border border-stone bg-ivory/90 px-2 py-0.5 text-[11px] text-muted"
					>
						Sold out
					</span>
				{/if}
			</div>

			{#if !product.primary_image}
				<div class="relative z-10 space-y-2 p-4">
					{#if product.fabric}
						<p class="text-xs text-muted">{product.fabric}</p>
					{/if}
					<p class="text-[11px] tracking-wider text-muted/80 uppercase">
						Garment photography pending
					</p>
				</div>
			{/if}
		</div>

		<div class="mt-4 space-y-1.5">
			<h3 class="font-serif text-lg leading-snug text-ink">
				<a
					href={resolve('/(shop)/products/[slug]', { slug: product.slug })}
					class="inline-flex min-h-11 items-center after:absolute after:inset-0 focus:outline-none"
				>
					{product.title}
				</a>
			</h3>

			{#if product.subtitle}
				<p class="line-clamp-2 text-sm text-muted">{product.subtitle}</p>
			{/if}
		</div>
	</div>

	<div class="mt-4 space-y-2.5 border-t border-stone/70 pt-3">
		<div class="flex flex-wrap items-baseline gap-2">
			<span class="text-sm font-medium text-ink">
				{formatInrFromPaise(product.min_price_paise)}
			</span>
			{#if showCompareAt && product.compare_at_price_paise != null}
				<span class="text-xs text-muted line-through">
					{formatInrFromPaise(product.compare_at_price_paise)}
				</span>
			{:else if showMrp}
				<span class="text-xs text-muted">MRP {formatInrFromPaise(product.mrp_paise)}</span>
			{/if}
		</div>

		<div class="flex flex-wrap items-center justify-between gap-2">
			<div class="flex items-center gap-1.5" aria-label="Available colourways">
				{#each product.colors as swatch (swatch.color_name)}
					<span
						title={`${swatch.color_name}${swatch.in_stock ? '' : ' (Sold out)'}`}
						class={`inline-block h-4 w-4 rounded-full border border-stone ${
							swatch.in_stock ? '' : 'opacity-45'
						}`}
						style:background-color={swatch.color_hex}
					></span>
				{/each}
			</div>

			{#if product.allow_custom_size}
				<span class="text-[11px] tracking-wider text-terracotta-deep uppercase"> Custom size </span>
			{/if}
		</div>
	</div>
</article>
