<script lang="ts">
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import { formatOrderStatusLabel } from '#lib/utils/orders.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{formatPageTitle('Orders & Invoices')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4 border-b border-stone pb-6">
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Order History</p>
			<h1 class="font-serif text-3xl tracking-tight text-ink">Orders &amp; GST Invoices</h1>
			<p class="text-sm text-muted">
				Track payments, custom tailoring timelines, dispatch details, and download-ready tax
				invoices.
			</p>
		</div>

		<a
			href={resolve('/(account)/account')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; Account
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

	{#if data.orders.length === 0}
		<div class="space-y-4 rounded-md border border-stone bg-linen/50 p-10 text-center">
			<h2 class="font-serif text-2xl text-ink">You have not placed any orders yet</h2>
			<a
				href={resolve('/(shop)')}
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
			>
				Browse Collections
			</a>
		</div>
	{:else}
		<div class="space-y-4">
			{#each data.orders as order (order.id)}
				<article
					class="flex flex-wrap items-center justify-between gap-4 rounded-md border border-stone bg-ivory p-5"
				>
					<div class="space-y-1">
						<div class="flex flex-wrap items-center gap-2.5">
							<h2 class="font-mono text-base font-medium text-ink">{order.order_number}</h2>
							<span class="rounded-sm border border-stone bg-linen px-2 py-0.5 text-xs text-ink">
								{formatOrderStatusLabel(order.status)}
							</span>
						</div>
						<p class="text-xs text-muted">
							Placed {formatKolkataDateTime(order.created_at)} &bull; {order.item_count}
							{order.item_count === 1 ? 'garment' : 'garments'} &bull; {order.shipping_city}, {order.shipping_pincode}
						</p>
						{#if order.invoice_number}
							<p class="text-xs text-muted">
								Tax Invoice: <span class="font-mono text-ink">{order.invoice_number}</span>
							</p>
						{/if}
					</div>

					<div class="flex items-center gap-4">
						<p class="font-serif text-lg font-medium text-ink">
							{formatInrFromPaise(order.grand_total_paise)}
						</p>
						<a
							href={resolve('/(account)/orders/[id]', { id: order.id })}
							class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
						>
							View Details
						</a>
					</div>
				</article>
			{/each}
		</div>

		{#if data.nextCursor}
			<form method="GET" action={resolve('/(account)/orders')} class="flex justify-center pt-4">
				<input type="hidden" name="cursor" value={data.nextCursor} />
				<button
					type="submit"
					class="inline-flex min-h-11 items-center rounded-sm border border-ink px-6 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
				>
					Load Older Orders
				</button>
			</form>
		{/if}
	{/if}
</section>
