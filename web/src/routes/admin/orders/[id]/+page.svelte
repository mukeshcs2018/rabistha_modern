<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import {
		formatOrderStatusLabel,
		formatPaymentStatusLabel,
		formatRefundStatusLabel,
		getAllowedAdminNextStatuses,
		parseSafeTrackingUrl
	} from '#lib/utils/orders.ts';
	import { formatGstRatePercent } from '#lib/utils/tax.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let busy = $state(false);

	let detail = $derived(data.detail);
	let canWrite = $derived(data.user.permissions.includes('orders:write'));
	let nextStatuses = $derived(detail ? getAllowedAdminNextStatuses(detail.order.status) : []);
	let hasReadyItems = $derived(detail ? detail.order.items.some((i) => !i.is_custom_size) : false);
	let creditNotes = $derived(detail?.order.credit_notes ?? []);
	let canRefundMore = $derived(
		detail
			? detail.captured_paise > 0 &&
					detail.refundable_remaining_paise > 0 &&
					['paid', 'processing', 'shipped', 'delivered', 'cancelled'].includes(detail.order.status)
			: false
	);
	let safeTrackingUrl = $derived(detail ? parseSafeTrackingUrl(detail.order.tracking_url) : null);

	const handleSubmit: SubmitFunction = () => {
		busy = true;
		return async ({ update }) => {
			busy = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>
		{formatPageTitle(
			detail ? `Order ${detail.order.order_number} — Studio Admin` : 'Order Detail — Studio Admin'
		)}
	</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4 border-b border-stone pb-6">
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Studio Admin &bull; Order</p>
			{#if detail}
				<div class="flex flex-wrap items-center gap-3">
					<h1 class="font-mono text-2xl tracking-tight text-ink sm:text-3xl">
						{detail.order.order_number}
					</h1>
					<span
						class="rounded-sm border border-stone bg-linen px-3 py-1 text-xs font-medium text-ink"
					>
						{formatOrderStatusLabel(detail.order.status)}
					</span>
				</div>
				<p class="text-xs text-muted">
					Customer: <strong class="text-ink">{detail.customer.full_name}</strong>
					({detail.customer.email}) &bull; Created {formatKolkataDateTime(detail.order.created_at)}
				</p>
			{/if}
		</div>
		<a
			href={resolve('/admin/orders')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; All Orders
		</a>
	</div>

	{#if !data.allowed || !detail}
		<div class="rounded-md border border-stone bg-linen/60 p-6 text-sm text-muted">
			Your current account role does not include <code>orders:read</code> permission.
		</div>
	{:else}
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

		<div class="grid gap-6 md:grid-cols-2">
			<div class="space-y-2 rounded-md border border-stone bg-ivory p-5 text-sm">
				<h2 class="font-serif text-xl text-ink">Delivery &amp; Tracking</h2>
				<p class="font-medium text-ink">{detail.order.shipping_recipient_name}</p>
				<p class="text-xs text-muted">
					{detail.order.shipping_line1}{detail.order.shipping_line2
						? `, ${detail.order.shipping_line2}`
						: ''}
				</p>
				<p class="text-xs text-muted">
					{detail.order.shipping_city}, {detail.order.shipping_state} &ndash;
					<strong class="text-ink">{detail.order.shipping_pincode}</strong>
				</p>
				<p class="text-xs text-muted">Phone: {detail.order.shipping_phone}</p>
				{#if detail.order.tracking_number}
					<p class="pt-2 text-xs text-ink">
						Courier: {detail.order.tracking_carrier} &bull; AWB:
						<span class="font-mono">{detail.order.tracking_number}</span>
						{#if safeTrackingUrl}
							<span class="block text-muted">{safeTrackingUrl}</span>
						{/if}
					</p>
				{/if}
				{#if detail.order.paid_at}
					<p class="text-xs text-muted">Paid: {formatKolkataDateTime(detail.order.paid_at)}</p>
				{/if}
				{#if detail.order.shipped_at}
					<p class="text-xs text-muted">
						Shipped: {formatKolkataDateTime(detail.order.shipped_at)}
					</p>
				{/if}
				{#if detail.order.delivered_at}
					<p class="text-xs text-muted">
						Delivered: {formatKolkataDateTime(detail.order.delivered_at)}
					</p>
				{/if}
				{#if detail.order.cancel_reason}
					<p class="text-xs text-terracotta-deep">
						Cancel reason: {detail.order.cancel_reason}
					</p>
				{/if}
			</div>

			<div class="space-y-2 rounded-md border border-stone bg-ivory p-5 text-sm">
				<h2 class="font-serif text-xl text-ink">Financials &amp; Refund Balance</h2>
				<dl class="space-y-2 text-xs">
					<div class="flex justify-between">
						<dt class="text-muted">Garments + Shipping (Incl. GST)</dt>
						<dd class="font-medium text-ink">
							{formatInrFromPaise(detail.order.grand_total_paise)}
						</dd>
					</div>
					<div class="flex justify-between">
						<dt class="text-muted">Taxable + GST ({detail.order.supply_type})</dt>
						<dd class="text-ink">
							{formatInrFromPaise(detail.order.taxable_total_paise)} +
							{formatInrFromPaise(detail.order.total_gst_paise)}
						</dd>
					</div>
					<div class="flex justify-between">
						<dt class="text-muted">Captured Payment</dt>
						<dd class="text-ink">{formatInrFromPaise(detail.captured_paise)}</dd>
					</div>
					<div class="flex justify-between">
						<dt class="text-muted">Processed Refunds</dt>
						<dd class="text-terracotta-deep">{formatInrFromPaise(detail.total_refunded_paise)}</dd>
					</div>
					<div class="flex justify-between border-t border-stone pt-2 font-medium text-ink">
						<dt>Remaining Refundable</dt>
						<dd>{formatInrFromPaise(detail.refundable_remaining_paise)}</dd>
					</div>
				</dl>
			</div>
		</div>

		{#if canWrite && nextStatuses.length > 0}
			<div class="space-y-4 rounded-md border border-stone bg-linen/50 p-6 text-sm">
				<h2 class="font-serif text-xl text-ink">Fulfilment Transition</h2>
				<div class="flex flex-wrap gap-3">
					{#if nextStatuses.includes('processing')}
						<form method="POST" action="?/updateStatus" {@attach enhance(handleSubmit)}>
							<input type="hidden" name="target_status" value="processing" />
							<button
								type="submit"
								disabled={busy}
								class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
							>
								Mark Preparing at Atelier
							</button>
						</form>
					{/if}
					{#if nextStatuses.includes('delivered')}
						<form method="POST" action="?/updateStatus" {@attach enhance(handleSubmit)}>
							<input type="hidden" name="target_status" value="delivered" />
							<button
								type="submit"
								disabled={busy}
								class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
							>
								Mark Delivered
							</button>
						</form>
					{/if}
				</div>

				{#if nextStatuses.includes('shipped')}
					<form
						method="POST"
						action="?/updateStatus"
						{@attach enhance(handleSubmit)}
						class="grid gap-4 border-t border-stone pt-4 sm:grid-cols-3"
					>
						<input type="hidden" name="target_status" value="shipped" />
						<div class="space-y-1">
							<label for="ship-carrier" class="block text-xs tracking-wider text-muted uppercase">
								Courier / Carrier
							</label>
							<input
								id="ship-carrier"
								name="tracking_carrier"
								required
								placeholder="BlueDart"
								class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
							/>
						</div>
						<div class="space-y-1">
							<label for="ship-number" class="block text-xs tracking-wider text-muted uppercase">
								AWB / Tracking No.
							</label>
							<input
								id="ship-number"
								name="tracking_number"
								required
								placeholder="BD123456789"
								class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
							/>
						</div>
						<div class="space-y-1">
							<label for="ship-url" class="block text-xs tracking-wider text-muted uppercase">
								Tracking URL (optional https://)
							</label>
							<input
								id="ship-url"
								name="tracking_url"
								type="url"
								placeholder="https://..."
								class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
							/>
						</div>
						<div class="sm:col-span-3">
							<button
								type="submit"
								disabled={busy}
								class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
							>
								Mark Shipped &amp; Notify Customer
							</button>
						</div>
					</form>
				{/if}
			</div>
		{/if}

		{#if canWrite && (detail.order.status === 'paid' || detail.order.status === 'processing')}
			<form
				method="POST"
				action="?/cancelOrder"
				{@attach enhance(handleSubmit)}
				class="space-y-4 rounded-md border border-terracotta/40 bg-terracotta/5 p-6 text-sm"
			>
				<h2 class="font-serif text-xl text-terracotta-deep">Cancel Order &amp; Issue Refund</h2>
				<div class="space-y-1">
					<label for="cancel-reason" class="block text-xs tracking-wider text-muted uppercase">
						Cancellation Reason
					</label>
					<input
						id="cancel-reason"
						name="reason"
						required
						minlength="3"
						maxlength="300"
						placeholder="e.g. Garment failed final embroidery inspection"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>
				{#if hasReadyItems}
					<label class="flex items-start gap-2.5 text-xs text-ink">
						<input type="checkbox" name="restock_items" class="mt-0.5 size-4 accent-ink" />
						<span>
							Restock undamaged ready-size garments back to inventory (unchecked by default; custom
							tailored pieces never touch ready stock).
						</span>
					</label>
				{/if}
				<button
					type="submit"
					disabled={busy}
					class="inline-flex min-h-11 items-center rounded-sm border border-terracotta-deep px-5 text-xs font-medium tracking-wider text-terracotta-deep uppercase hover:bg-terracotta-deep hover:text-ivory"
				>
					Cancel Order &amp; Refund Remaining Balance
				</button>
			</form>
		{/if}

		{#if canWrite && canRefundMore}
			<form
				method="POST"
				action="?/createRefund"
				{@attach enhance(handleSubmit)}
				class="space-y-5 rounded-md border border-stone bg-ivory p-6 text-sm"
			>
				<div>
					<h2 class="font-serif text-xl text-ink">
						Issue Full or Partial Refund &amp; Credit Note
					</h2>
					<p class="text-xs text-muted">
						Select specific item quantities and/or shipping refund, or enter a custom adjustment
						amount in rupees.
					</p>
				</div>

				<div class="overflow-x-auto">
					<table class="w-full border-collapse text-left text-xs">
						<thead>
							<tr
								class="border-b border-stone bg-linen/70 text-[11px] tracking-wider text-muted uppercase"
							>
								<th class="px-3 py-2">Garment</th>
								<th class="px-3 py-2">Purchased / Refunded</th>
								<th class="px-3 py-2">Unit Total</th>
								<th class="px-3 py-2">Refund Qty</th>
								<th class="px-3 py-2">Restock Ready Stock</th>
							</tr>
						</thead>
						<tbody class="divide-y divide-stone/60">
							{#each detail.order.items as item (item.id)}
								<tr>
									<td class="px-3 py-3">
										<p class="font-medium text-ink">{item.product_title}</p>
										<p class="text-[11px] text-muted">
											{item.sku} &bull; {item.color_name} &bull;
											{item.is_custom_size ? 'Custom Tailored' : `Size ${item.size_code}`} &bull; GST
											{formatGstRatePercent(item.gst_rate_bps)}
										</p>
									</td>
									<td class="px-3 py-3">
										{item.quantity} purchased / {item.refunded_qty} refunded
									</td>
									<td class="px-3 py-3">{formatInrFromPaise(item.unit_inclusive_paise)}</td>
									<td class="px-3 py-3">
										<input
											aria-label={`Refund quantity for ${item.sku}`}
											name={`item_qty_${item.id}`}
											type="number"
											min="0"
											max={Math.max(0, item.quantity - item.refunded_qty)}
											value="0"
											disabled={Math.max(0, item.quantity - item.refunded_qty) === 0}
											class="min-h-11 w-20 rounded-sm border border-stone bg-ivory px-2 text-sm text-ink"
										/>
									</td>
									<td class="px-3 py-3">
										{#if item.is_custom_size}
											<span class="text-muted">Custom tailored (no ready stock)</span>
										{:else if Math.max(0, item.quantity - item.refunded_qty) > 0}
											<label class="inline-flex items-center gap-2 text-ink">
												<input
													type="checkbox"
													name={`item_restock_${item.id}`}
													class="size-4 accent-ink"
												/>
												<span>Restock</span>
											</label>
										{:else}
											<span class="text-muted">&mdash;</span>
										{/if}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>

				<div class="grid gap-4 sm:grid-cols-3">
					<div class="space-y-1">
						<label for="refund-shipping" class="block text-xs tracking-wider text-muted uppercase">
							Shipping Refund (Rs, max {formatInrFromPaise(detail.refundable_shipping_paise)})
						</label>
						<input
							id="refund-shipping"
							name="shipping_refund_rupees"
							value="0"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
						/>
					</div>
					<div class="space-y-1">
						<label for="refund-custom" class="block text-xs tracking-wider text-muted uppercase">
							Or Custom Adjustment (Rs)
						</label>
						<input
							id="refund-custom"
							name="custom_amount_rupees"
							placeholder="Leave blank if refunding items"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
						/>
					</div>
					<div class="space-y-1">
						<label for="refund-reason" class="block text-xs tracking-wider text-muted uppercase">
							Refund Reason
						</label>
						<input
							id="refund-reason"
							name="reason"
							required
							minlength="3"
							maxlength="300"
							placeholder="Torn embroidery seam on 1 piece"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
						/>
					</div>
				</div>

				<button
					type="submit"
					disabled={busy}
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
				>
					Process Refund &amp; Issue Credit Note
				</button>
			</form>
		{/if}

		{#if detail.order.invoice || creditNotes.length > 0}
			<div class="space-y-3 rounded-md border border-stone bg-linen/50 p-6 text-xs">
				<h2 class="font-serif text-xl text-ink">GST Invoice &amp; Credit Notes</h2>
				{#if detail.order.invoice}
					<p class="text-ink">
						Invoice <span class="font-mono font-medium">{detail.order.invoice.invoice_number}</span>
						&bull; {formatInrFromPaise(detail.order.invoice.grand_total_paise)} (GST
						{formatInrFromPaise(detail.order.invoice.total_gst_paise)}) &bull; Issued
						{formatKolkataDateTime(detail.order.invoice.issued_at)}
					</p>
				{/if}
				{#each creditNotes as cn (cn.id)}
					<p class="text-terracotta-deep">
						Credit Note <span class="font-mono font-medium">{cn.credit_note_number}</span> &bull;
						{formatInrFromPaise(cn.grand_total_paise)} (GST
						{formatInrFromPaise(cn.total_gst_paise)}) &bull; {cn.reason}
					</p>
				{/each}
			</div>
		{/if}

		<div class="space-y-3 rounded-md border border-stone bg-ivory p-5 text-xs">
			<h2 class="font-serif text-lg text-ink">Payments &amp; Refund Ledger</h2>
			{#each detail.order.payments as pay (pay.id)}
				<div
					class="flex flex-wrap items-center justify-between gap-2 border-b border-stone/50 pb-2"
				>
					<span>
						<strong>{formatPaymentStatusLabel(pay.status)}</strong>
						<span class="font-mono text-muted">
							&bull; {pay.razorpay_order_id}
							{pay.razorpay_payment_id ? ` / ${pay.razorpay_payment_id}` : ''}
						</span>
					</span>
					<span class="text-ink">{formatInrFromPaise(pay.amount_paise)}</span>
				</div>
			{/each}
			{#each detail.order.refunds as ref (ref.id)}
				<div
					class="flex flex-wrap items-center justify-between gap-3 border-b border-stone/40 pb-2"
				>
					<div class="space-y-0.5 text-terracotta-deep">
						<p>
							Refund ({formatRefundStatusLabel(ref.status)}): {ref.reason} &bull; Key:
							<span class="font-mono">{ref.internal_refund_key}</span>
							{ref.razorpay_refund_id ? ` • Rzp: ${ref.razorpay_refund_id}` : ''}
						</p>
						{#if ref.failure_reason}
							<p class="text-[11px]">{ref.failure_reason}</p>
						{/if}
					</div>
					<div class="flex items-center gap-3">
						<span class="font-medium text-ink">{formatInrFromPaise(ref.amount_paise)}</span>
						{#if canWrite && ref.status !== 'processed'}
							<form method="POST" action="?/retryRefund" {@attach enhance(handleSubmit)}>
								<input type="hidden" name="refund_id" value={ref.id} />
								<button
									type="submit"
									disabled={busy}
									class="inline-flex min-h-11 items-center rounded-sm border border-ink px-3 text-[11px] tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
								>
									Retry Refund
								</button>
							</form>
						{/if}
					</div>
				</div>
			{/each}
		</div>
	{/if}
</section>
