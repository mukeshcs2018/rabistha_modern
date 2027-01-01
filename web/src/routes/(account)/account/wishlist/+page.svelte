<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let removingId = $state<string | null>(null);

	function handleRemove(productId: string): SubmitFunction {
		return () => {
			removingId = productId;
			return async ({ update }) => {
				removingId = null;
				await update();
			};
		};
	}
</script>

<svelte:head>
	<title>{formatPageTitle('Saved Wishlist')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-14 sm:px-8">
	<div
		class="flex flex-col gap-4 border-b border-stone pb-6 sm:flex-row sm:items-end sm:justify-between"
	>
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Wishlist</p>
			<h1 class="font-serif text-3xl tracking-tight text-ink">Saved Pieces</h1>
			<p class="text-sm text-muted">Garments saved to {data.user.full_name}&rsquo;s account.</p>
		</div>

		<a
			href={resolve('/(account)/account')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; Back to account
		</a>
	</div>

	{#if data.loadError}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{data.loadError}
		</div>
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
		<div role="status" class="rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink">
			{form.successMessage}
		</div>
	{/if}

	{#if data.items.length === 0}
		<div class="space-y-4 rounded-md border border-stone bg-linen/50 p-10 text-center">
			<h2 class="font-serif text-2xl text-ink">No saved pieces yet</h2>
			<p class="mx-auto max-w-md text-sm text-muted">
				Save favourite linen and embroidered silhouettes from the store to revisit them here.
			</p>
			<div>
				<a
					href={resolve('/(shop)')}
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-sm font-medium text-ivory hover:bg-terracotta-deep"
				>
					Explore Collections
				</a>
			</div>
		</div>
	{:else}
		<div class="grid gap-6 sm:grid-cols-2 lg:grid-cols-3">
			{#each data.items as item (item.product_id)}
				<article class="flex flex-col justify-between rounded-md border border-stone bg-ivory p-4">
					<div>
						<a
							href={resolve('/(shop)/products/[slug]', { slug: item.slug })}
							class="relative block aspect-[3/4] overflow-hidden rounded-sm border border-stone/80 bg-linen"
						>
							{#if item.primary_image}
								<img
									src={item.primary_image.md_url}
									alt={item.primary_image.alt_text || item.title}
									width={item.primary_image.width}
									height={item.primary_image.height}
									class="h-full w-full object-cover"
								/>
							{:else}
								<div class="flex h-full items-center justify-center p-4 text-xs text-muted">
									Photo pending
								</div>
							{/if}
						</a>

						<div class="mt-4 space-y-1.5">
							<p class="text-[11px] tracking-[0.18em] text-terracotta uppercase">
								{item.category_name}
							</p>
							<h2 class="font-serif text-lg text-ink">
								<a
									href={resolve('/(shop)/products/[slug]', { slug: item.slug })}
									class="hover:underline"
								>
									{item.title}
								</a>
							</h2>
							{#if item.preferred_color_name}
								<p class="inline-flex items-center gap-1.5 text-xs text-muted">
									{#if item.preferred_color_hex}
										<span
											class="inline-block h-3 w-3 rounded-full border border-stone"
											style:background-color={item.preferred_color_hex}
										></span>
									{/if}
									<span>Preferred: {item.preferred_color_name}</span>
								</p>
							{/if}
						</div>
					</div>

					<div class="mt-4 space-y-3 border-t border-stone/70 pt-3">
						<div class="flex flex-wrap items-baseline gap-2">
							<span class="text-sm font-medium text-ink">
								{formatInrFromPaise(item.min_price_paise)}
							</span>
							{#if item.compare_at_price_paise != null}
								<span class="text-xs text-muted line-through">
									{formatInrFromPaise(item.compare_at_price_paise)}
								</span>
							{/if}
							{#if !item.in_stock && !item.allow_custom_size}
								<span class="text-xs text-muted">Sold out</span>
							{/if}
						</div>

						<div class="flex items-center justify-between gap-2">
							{#if item.preferred_color_name}
								<form method="GET" action={resolve('/(shop)/products/[slug]', { slug: item.slug })}>
									<input type="hidden" name="color" value={item.preferred_color_name} />
									<button
										type="submit"
										class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
									>
										Select Size
									</button>
								</form>
							{:else}
								<a
									href={resolve('/(shop)/products/[slug]', { slug: item.slug })}
									class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
								>
									Select Size
								</a>
							{/if}

							<form
								method="POST"
								action="?/removeItem"
								{@attach enhance(handleRemove(item.product_id))}
							>
								<input type="hidden" name="product_id" value={item.product_id} />
								<button
									type="submit"
									disabled={removingId === item.product_id}
									class="inline-flex min-h-11 items-center text-xs tracking-wider text-muted uppercase underline underline-offset-4 hover:text-terracotta-deep"
								>
									Remove
								</button>
							</form>
						</div>
					</div>
				</article>
			{/each}
		</div>
	{/if}
</section>
