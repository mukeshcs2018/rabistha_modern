<script lang="ts">
	import EmblaCarousel, { type EmblaCarouselType } from 'embla-carousel';
	import type { ApiSchemas } from '#lib/api/client.ts';

	type PublicMedia = ApiSchemas['PublicMediaDto'];

	interface Props {
		media: PublicMedia[];
		selectedColor: string;
		productTitle: string;
		categoryName: string;
		colorHex?: string;
	}

	let { media, selectedColor, productTitle, categoryName, colorHex }: Props = $props();

	let orderedMedia = $derived.by(() => {
		const target = selectedColor.trim().toLowerCase();
		if (!target) return media;

		const matching = media.filter((m) => m.color_name?.toLowerCase() === target);
		const shared = media.filter((m) => !m.color_name);
		const others = media.filter((m) => m.color_name && m.color_name.toLowerCase() !== target);

		if (matching.length > 0) {
			return [...matching, ...shared];
		}
		return [...shared, ...others];
	});

	let viewportEl = $state<HTMLDivElement | null>(null);
	let emblaApi = $state<EmblaCarouselType | null>(null);
	let activeIndex = $state(0);
	let zoomedItem = $state<PublicMedia | null>(null);

	function handleWindowKeydown(e: KeyboardEvent) {
		if (e.key === 'Escape' && zoomedItem) {
			zoomedItem = null;
		}
	}

	$effect(() => {
		const el = viewportEl;
		const slidesCount = orderedMedia.length;
		if (!el || slidesCount === 0) {
			emblaApi = null;
			activeIndex = 0;
			return;
		}

		const reduceMotion =
			typeof window !== 'undefined' &&
			window.matchMedia('(prefers-reduced-motion: reduce)').matches;

		const api = EmblaCarousel(el, {
			loop: slidesCount > 1,
			duration: reduceMotion ? 0 : 22
		});

		const syncSelection = () => {
			activeIndex = api.selectedScrollSnap();
		};
		api.on('select', syncSelection);
		api.on('reInit', syncSelection);
		emblaApi = api;
		activeIndex = 0;

		return () => {
			api.destroy();
			if (emblaApi === api) {
				emblaApi = null;
			}
		};
	});

	function selectSlide(idx: number) {
		emblaApi?.scrollTo(idx);
	}
</script>

<svelte:window onkeydown={handleWindowKeydown} />

{#if orderedMedia.length === 0}
	<div
		class="flex aspect-[3/4] flex-col justify-between rounded-md border border-stone bg-linen p-8"
	>
		<div class="flex items-center justify-between">
			<span class="text-xs tracking-[0.2em] text-terracotta uppercase">
				{categoryName}
			</span>
			{#if selectedColor && colorHex}
				<span class="inline-flex items-center gap-2 text-xs text-muted">
					<span
						class="inline-block h-3.5 w-3.5 rounded-full border border-stone"
						style:background-color={colorHex}
					></span>
					{selectedColor}
				</span>
			{/if}
		</div>

		<div class="space-y-2 border-t border-stone/70 pt-6">
			<p class="font-serif text-xl text-ink">{productTitle}</p>
			<p class="text-xs tracking-wider text-muted uppercase">Garment photography coming soon</p>
		</div>
	</div>
{:else}
	<div class="space-y-4">
		<div class="relative overflow-hidden rounded-md border border-stone bg-linen">
			<div
				bind:this={viewportEl}
				class="overflow-hidden"
				role="region"
				aria-roledescription="carousel"
				aria-label={`${productTitle} gallery`}
			>
				<div class="flex">
					{#each orderedMedia as item, idx (item.id)}
						<div class="min-w-0 flex-[0_0_100%]">
							<button
								type="button"
								onclick={() => (zoomedItem = item)}
								aria-label={`Inspect ${item.alt_text || productTitle} full resolution`}
								class="block w-full cursor-zoom-in focus:outline-none"
							>
								<img
									src={item.lg_url}
									srcset={`${item.sm_url} 400w, ${item.md_url} 800w, ${item.lg_url} 1400w`}
									sizes="(max-width: 1023px) 100vw, 50vw"
									width={item.width}
									height={item.height}
									alt={item.alt_text ||
										`${productTitle}${item.color_name ? ` in ${item.color_name}` : ''}`}
									fetchpriority={idx === 0 ? 'high' : undefined}
									loading={idx === 0 ? 'eager' : 'lazy'}
									decoding="async"
									class="aspect-[3/4] w-full object-cover"
								/>
							</button>
						</div>
					{/each}
				</div>
			</div>

			{#if orderedMedia.length > 1}
				<div
					class="pointer-events-none absolute inset-x-3 top-1/2 flex -translate-y-1/2 items-center justify-between"
				>
					<button
						type="button"
						onclick={() => emblaApi?.scrollPrev()}
						aria-label="Previous photo"
						class="pointer-events-auto inline-flex min-h-11 min-w-11 items-center justify-center rounded-full border border-stone bg-ivory/90 text-sm text-ink shadow-xs transition-colors hover:bg-ivory"
					>
						&larr;
					</button>
					<button
						type="button"
						onclick={() => emblaApi?.scrollNext()}
						aria-label="Next photo"
						class="pointer-events-auto inline-flex min-h-11 min-w-11 items-center justify-center rounded-full border border-stone bg-ivory/90 text-sm text-ink shadow-xs transition-colors hover:bg-ivory"
					>
						&rarr;
					</button>
				</div>
			{/if}

			<div
				class="pointer-events-none absolute right-3 bottom-3 rounded-sm bg-ivory/90 px-2.5 py-1 text-xs text-ink"
			>
				{activeIndex + 1} / {orderedMedia.length} &bull; Tap photo to zoom
			</div>
		</div>

		{#if orderedMedia.length > 1}
			<div class="flex gap-3 overflow-x-auto pb-1" role="tablist" aria-label="Gallery thumbnails">
				{#each orderedMedia as thumb, idx (thumb.id)}
					<button
						type="button"
						role="tab"
						aria-selected={activeIndex === idx}
						aria-label={`View photo ${idx + 1}${thumb.alt_text ? `: ${thumb.alt_text}` : ''}`}
						onclick={() => selectSlide(idx)}
						class={`relative h-20 w-16 shrink-0 overflow-hidden rounded-sm border transition-colors ${
							activeIndex === idx
								? 'border-ink ring-1 ring-ink'
								: 'border-stone opacity-75 hover:opacity-100'
						}`}
					>
						<img
							src={thumb.sm_url}
							width={thumb.width}
							height={thumb.height}
							alt=""
							loading="lazy"
							decoding="async"
							class="h-full w-full object-cover"
						/>
					</button>
				{/each}
			</div>
		{/if}
	</div>
{/if}

{#if zoomedItem}
	<div
		role="dialog"
		aria-modal="true"
		aria-label={`${productTitle} zoomed view`}
		class="fixed inset-0 z-50 flex flex-col items-center justify-center bg-ink/90 p-4 sm:p-8"
	>
		<div class="mb-3 flex w-full max-w-4xl items-center justify-between text-ivory">
			<p class="text-sm">{zoomedItem.alt_text || productTitle}</p>
			<button
				type="button"
				onclick={() => (zoomedItem = null)}
				class="inline-flex min-h-11 items-center rounded-sm border border-ivory/40 px-4 text-xs tracking-wider uppercase hover:bg-ivory hover:text-ink"
			>
				Close
			</button>
		</div>
		<img
			src={zoomedItem.lg_url}
			width={zoomedItem.width}
			height={zoomedItem.height}
			alt={zoomedItem.alt_text || productTitle}
			class="max-h-[85vh] w-auto max-w-full rounded-sm object-contain"
		/>
	</div>
{/if}
