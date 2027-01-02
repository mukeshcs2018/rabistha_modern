<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import { formatOrderStatusLabel } from '#lib/utils/orders.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let busy = $state(false);
	let canWriteOrders = $derived(data.user.permissions.includes('orders:write'));

	const handleSubmit: SubmitFunction = () => {
		busy = true;
		return async ({ update }) => {
			busy = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Orders & Refunds — Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="space-y-2">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Studio Admin</p>
		<h1 class="font-serif text-3xl tracking-tight">Orders, Fulfilment &amp; Refunds</h1>
		<p class="text-sm text-muted">
			Manage customer orders, shipping tracking, cancellations, Razorpay refunds, and GST credit
			notes.
		</p>
	</div>

	{#if !data.allowed}
		<div class="rounded-md border border-stone bg-linen/60 p-6 text-sm text-muted">
			Your current account role does not include <code>orders:read</code> permission.
		</div>
	{:else}
		{#if data.failedRefundCount > 0 || data.failedWebhookCount > 0}
			<div
				role="alert"
				class="flex flex-wrap items-center justify-between gap-3 rounded-md border border-terracotta/50 bg-terracotta/10 px-5 py-4 text-sm text-terracotta-deep"
			>
				<div>
					<p class="font-medium">Attention Required</p>
					<p class="text-xs">
						{data.failedRefundCount} failed refund(s) &bull; {data.failedWebhookCount} failed Razorpay
						webhook event(s).
					</p>
				</div>
				<form method="GET" action={resolve('/admin/orders')}>
					<input type="hidden" name="attention_only" value="true" />
					<button
						type="submit"
						class="inline-flex min-h-11 items-center rounded-sm border border-terracotta-deep px-4 text-xs font-medium tracking-wider uppercase hover:bg-terracotta-deep hover:text-ivory"
					>
						Show Attention Queue
					</button>
				</form>
			</div>
		{/if}

		<form
			method="GET"
			action={resolve('/admin/orders')}
			class="grid gap-4 rounded-md border border-stone bg-linen/50 p-5 sm:grid-cols-[1.5fr_1fr_1fr_auto]"
		>
			<div class="space-y-1.5">
				<label for="filter-q" class="block text-xs tracking-wider text-muted uppercase">
					Order #, email, phone or Razorpay ID
				</label>
				<input
					id="filter-q"
					name="q"
					type="search"
					value={data.filters.q}
					placeholder="RBS-2027..."
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				/>
			</div>

			<div class="space-y-1.5">
				<label for="filter-status" class="block text-xs tracking-wider text-muted uppercase">
					Status
				</label>
				<select
					id="filter-status"
					name="status"
					value={data.filters.status}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				>
					<option value="">All statuses</option>
					<option value="pending">pending</option>
					<option value="paid">paid</option>
					<option value="processing">processing</option>
					<option value="shipped">shipped</option>
					<option value="delivered">delivered</option>
					<option value="expired">expired</option>
					<option value="cancelled">cancelled</option>
				</select>
			</div>

			<div class="space-y-1.5">
				<label for="filter-custom" class="block text-xs tracking-wider text-muted uppercase">
					Tailoring
				</label>
				<select
					id="filter-custom"
					name="has_custom_items"
					value={data.filters.hasCustomItems}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				>
					<option value="">All garments</option>
					<option value="true">Custom tailored only</option>
					<option value="false">Ready-size only</option>
				</select>
			</div>

			<div class="flex items-end gap-2">
				<button
					type="submit"
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep"
				>
					Filter
				</button>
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

		{#if data.orders.length === 0}
			<div class="rounded-md border border-stone bg-ivory p-8 text-center text-sm text-muted">
				No orders match the current filters.
			</div>
		{:else}
			<div class="overflow-x-auto rounded-md border border-stone bg-ivory">
				<table class="w-full border-collapse text-left text-sm">
					<thead>
						<tr
							class="border-b border-stone bg-linen/70 text-xs tracking-wider text-muted uppercase"
						>
							<th class="px-4 py-3">Order &amp; Date</th>
							<th class="px-4 py-3">Customer</th>
							<th class="px-4 py-3">Status &amp; Invoice</th>
							<th class="px-4 py-3 text-right">Amount</th>
							<th class="px-4 py-3 text-right">Action</th>
						</tr>
					</thead>
					<tbody class="divide-y divide-stone/60">
						{#each data.orders as ord (ord.id)}
							<tr>
								<td class="px-4 py-3">
									<p class="font-mono font-medium text-ink">{ord.order_number}</p>
									<p class="text-xs text-muted">{formatKolkataDateTime(ord.created_at)}</p>
									{#if ord.has_custom_items}
										<span
											class="mt-1 inline-block rounded-sm bg-linen px-2 py-0.5 text-[11px] text-ink"
										>
											Custom Tailoring
										</span>
									{/if}
								</td>
								<td class="px-4 py-3">
									<p class="font-medium text-ink">{ord.customer_name}</p>
									<p class="text-xs text-muted">{ord.customer_email}</p>
									<p class="text-[11px] text-muted">
										{ord.shipping_city}, {ord.shipping_state} &ndash; {ord.shipping_pincode}
									</p>
								</td>
								<td class="px-4 py-3">
									<span
										class="inline-block rounded-sm border border-stone bg-linen px-2.5 py-0.5 text-xs font-medium text-ink"
									>
										{formatOrderStatusLabel(ord.status)}
									</span>
									{#if ord.has_failed_refund}
										<span
											class="ml-1 inline-block rounded-sm bg-terracotta/15 px-2 py-0.5 text-[11px] font-medium text-terracotta-deep"
										>
											Refund Failed
										</span>
									{/if}
									{#if ord.invoice_number}
										<p class="mt-1 font-mono text-[11px] text-muted">{ord.invoice_number}</p>
									{/if}
									{#if ord.tracking_number}
										<p class="font-mono text-[11px] text-muted">
											{ord.tracking_carrier}: {ord.tracking_number}
										</p>
									{/if}
								</td>
								<td class="px-4 py-3 text-right">
									<p class="font-medium text-ink">{formatInrFromPaise(ord.grand_total_paise)}</p>
									{#if ord.total_refunded_paise > 0}
										<p class="text-xs text-terracotta-deep">
											Refunded {formatInrFromPaise(ord.total_refunded_paise)}
										</p>
									{/if}
									<p class="text-[11px] text-muted">{ord.item_count} item(s)</p>
								</td>
								<td class="px-4 py-3 text-right">
									<a
										href={resolve('/admin/orders/[id]', { id: ord.id })}
										class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
									>
										Manage
									</a>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>

			{#if data.nextCursor}
				<form method="GET" action={resolve('/admin/orders')} class="flex justify-end">
					{#if data.filters.q}
						<input type="hidden" name="q" value={data.filters.q} />
					{/if}
					{#if data.filters.status}
						<input type="hidden" name="status" value={data.filters.status} />
					{/if}
					{#if data.filters.hasCustomItems}
						<input type="hidden" name="has_custom_items" value={data.filters.hasCustomItems} />
					{/if}
					{#if data.filters.attentionOnly}
						<input type="hidden" name="attention_only" value="true" />
					{/if}
					<input type="hidden" name="cursor" value={data.nextCursor} />
					<button
						type="submit"
						class="inline-flex min-h-11 items-center rounded-sm border border-stone px-5 text-xs tracking-wider text-ink uppercase hover:border-ink"
					>
						Next Page &rarr;
					</button>
				</form>
			{/if}
		{/if}

		{#if data.webhooks.length > 0}
			<div class="space-y-4 rounded-md border border-stone bg-linen/40 p-6">
				<div>
					<h2 class="font-serif text-xl text-ink">Recent Razorpay Webhook Deliveries</h2>
					<p class="text-xs text-muted">
						Failed webhook events can be safely re-queued without duplicate billing.
					</p>
				</div>
				<div class="space-y-2 text-xs">
					{#each data.webhooks as evt (evt.id)}
						<div
							class="flex flex-wrap items-center justify-between gap-3 rounded-sm border border-stone bg-ivory px-4 py-3"
						>
							<div class="space-y-0.5">
								<p class="font-mono text-ink">
									{evt.event_type} &bull; {evt.event_id}
								</p>
								<p class="text-muted">
									Status: <strong class="text-ink">{evt.status}</strong> &bull; Attempts: {evt.attempts}
									&bull; Received {formatKolkataDateTime(evt.received_at)}
								</p>
								{#if evt.error_message}
									<p class="text-terracotta-deep">{evt.error_message}</p>
								{/if}
							</div>
							{#if evt.status === 'failed' && canWriteOrders}
								<form method="POST" action="?/retryWebhook" {@attach enhance(handleSubmit)}>
									<input type="hidden" name="webhook_id" value={evt.id} />
									<button
										type="submit"
										disabled={busy}
										class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
									>
										Retry Webhook
									</button>
								</form>
							{/if}
						</div>
					{/each}
				</div>
			</div>
		{/if}
	{/if}
</section>
