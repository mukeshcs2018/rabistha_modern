<script lang="ts">
	import { resolve } from '$app/paths';
	import { formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import { formatReturnReasonLabel, formatReturnStatusLabel } from '#lib/utils/returns.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{formatPageTitle('My Returns')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4 border-b border-stone pb-6">
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Returns &amp; Refunds</p>
			<h1 class="font-serif text-3xl tracking-tight text-ink">My Return Requests</h1>
			<p class="text-sm text-muted">
				Defective or torn items only{#if data.settings}
					&bull; Within {data.settings.return_window_days} days of delivery (up to
					{data.settings.max_photos_per_return} private evidence photos)
				{/if}.
			</p>
		</div>

		<div class="flex flex-wrap items-center gap-3">
			<a
				href={resolve('/(account)/orders')}
				class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
			>
				Orders &amp; Invoices
			</a>
			<a
				href={resolve('/(account)/account')}
				class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
			>
				&larr; Account
			</a>
		</div>
	</div>

	{#if data.loadError}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{data.loadError}
		</div>
	{/if}

	{#if data.returns.length === 0}
		<div class="space-y-4 rounded-md border border-stone bg-linen/50 p-10 text-center">
			<h2 class="font-serif text-2xl text-ink">No return requests submitted</h2>
			<p class="mx-auto max-w-md text-sm text-muted">
				If a delivered garment arrived defective or torn, open that order in Orders &amp; Invoices
				to submit photos within the return window.
			</p>
			<a
				href={resolve('/(account)/orders')}
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
			>
				View Delivered Orders
			</a>
		</div>
	{:else}
		<div class="space-y-4">
			{#each data.returns as ret (ret.id)}
				<article
					class="flex flex-wrap items-center justify-between gap-4 rounded-md border border-stone bg-ivory p-5"
				>
					<div class="space-y-1">
						<div class="flex flex-wrap items-center gap-2.5">
							<h2 class="font-mono text-base font-medium text-ink">{ret.return_number}</h2>
							<span class="rounded-sm border border-stone bg-linen px-2 py-0.5 text-xs text-ink">
								{formatReturnStatusLabel(ret.status)}
							</span>
						</div>
						<p class="text-xs text-muted">
							Order <span class="font-mono text-ink">{ret.order_number}</span> &bull;
							{formatReturnReasonLabel(ret.reason_category)} &bull; {ret.item_count}
							{ret.item_count === 1 ? 'item' : 'items'} &bull; {ret.photo_count}
							{ret.photo_count === 1 ? 'photo' : 'photos'}
						</p>
						<p class="text-xs text-muted">
							Requested {formatKolkataDateTime(ret.requested_at)}
							{#if ret.decided_at}
								&bull; Reviewed {formatKolkataDateTime(ret.decided_at)}
							{/if}
						</p>
					</div>

					<a
						href={resolve('/(account)/account/returns/[id]', { id: ret.id })}
						class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
					>
						View Details
					</a>
				</article>
			{/each}
		</div>
	{/if}
</section>
