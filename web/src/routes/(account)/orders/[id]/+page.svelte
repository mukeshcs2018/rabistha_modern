<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import OrderReturnsSection from '#lib/components/shop/OrderReturnsSection.svelte';
	import { enhance } from '$app/forms';
	import { invalidateAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import {
		formatOrderStatusLabel,
		formatPaymentStatusLabel,
		formatRefundStatusLabel,
		parseSafeTrackingUrl
	} from '#lib/utils/orders.ts';
	import { formatGstRatePercent } from '#lib/utils/tax.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let busy = $state(false);
	let safeTrackingUrl = $derived(parseSafeTrackingUrl(data.order.tracking_url));
	let creditNotes = $derived(data.order.credit_notes ?? []);

	const handleSubmit: SubmitFunction = () => {
		busy = true;
		return async ({ update }) => {
			busy = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle(`Order ${data.order.order_number}`)}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4 border-b border-stone pb-6">
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Order Reference</p>
			<div class="flex flex-wrap items-center gap-3">
				<h1 class="font-mono text-2xl tracking-tight text-ink sm:text-3xl">
					{data.order.order_number}
				</h1>
				<span
					class="rounded-sm border border-stone bg-linen px-3 py-1 text-xs font-medium text-ink"
				>
					{formatOrderStatusLabel(data.order.status)}
				</span>
			</div>
			<p class="text-xs text-muted">Placed on {formatKolkataDateTime(data.order.created_at)}</p>
		</div>

		<a
			href={resolve('/(account)/orders')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; All Orders
		</a>
	</div>

	{#if data.paymentState === 'confirming' || (data.order.status === 'pending' && data.order.payments.some((p) => p.status === 'authorized'))}
		<div role="status" class="space-y-2 rounded-sm border border-ink bg-linen p-4 text-sm text-ink">
			<p class="font-medium">Confirming payment with Razorpay&hellip;</p>
			<p class="text-xs text-muted">
				Your bank authorization is being settled. Refresh below in a few seconds if it has not
				updated automatically.
			</p>
			<button
				type="button"
				onclick={() => void invalidateAll()}
				class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
			>
				Refresh Order Status
			</button>
		</div>
	{:else if data.paymentState === 'paid'}
		<div role="status" class="rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink">
			Payment captured and confirmed. Your GST invoice has been generated below.
		</div>
	{:else if data.paymentState === 'refunded'}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			Payment arrived after reservation expiry and stock was no longer available. An automatic
			refund has been initiated.
		</div>
	{:else if data.paymentState === 'failed' || data.paymentState === 'invalid_signature'}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			Payment could not be verified ({data.paymentState}). You can retry from Checkout if your
			reservation is still active.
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

	{#if data.order.status === 'pending'}
		<div
			class="flex flex-wrap items-center justify-between gap-4 rounded-md border border-stone bg-linen/70 p-5 text-sm"
		>
			<div class="space-y-1">
				<p class="font-medium text-ink">
					Reservation held until {formatKolkataDateTime(data.order.expires_at)}
				</p>
				<p class="text-xs text-muted">Complete payment at Checkout or release the reservation.</p>
			</div>
			<div class="flex flex-wrap gap-3">
				<a
					href={resolve('/(checkout)/checkout')}
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
				>
					Go to Checkout
				</a>
				<form method="POST" action="?/cancelPending" {@attach enhance(handleSubmit)}>
					<button
						type="submit"
						disabled={busy}
						class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-muted uppercase hover:border-ink hover:text-ink"
					>
						Cancel Reservation
					</button>
				</form>
			</div>
		</div>
	{/if}

	<div class="grid gap-6 md:grid-cols-2">
		<div class="space-y-2 rounded-md border border-stone bg-ivory p-5 text-sm">
			<h2 class="font-serif text-xl text-ink">Delivery Details</h2>
			<p class="font-medium text-ink">{data.order.shipping_recipient_name}</p>
			<p class="text-xs text-muted">
				{data.order.shipping_line1}{data.order.shipping_line2
					? `, ${data.order.shipping_line2}`
					: ''}
			</p>
			<p class="text-xs text-muted">
				{data.order.shipping_city}, {data.order.shipping_state} &ndash;
				<strong class="text-ink">{data.order.shipping_pincode}</strong>
			</p>
			<p class="text-xs text-muted">Phone: {data.order.shipping_phone}</p>
			<p class="pt-1 text-xs text-muted">
				Estimated transit: {data.order.delivery_days_min}&ndash;{data.order.delivery_days_max}
				business days ({data.order.shipping_zone_name} from {data.order.origin_pincode}).
				{#if data.order.custom_tailoring_days_min != null && data.order.custom_tailoring_days_max != null}
					Plus {data.order.custom_tailoring_days_min}&ndash;{data.order.custom_tailoring_days_max}
					extra tailoring days.
				{/if}
			</p>
			{#if data.order.tracking_number}
				<p class="pt-2 text-xs text-ink">
					Tracking ({data.order.tracking_carrier}):
					<span class="font-mono">{data.order.tracking_number}</span>
					{#if safeTrackingUrl}
						<span class="ml-2 text-muted">({safeTrackingUrl})</span>
					{/if}
				</p>
			{/if}
			{#if data.order.shipped_at}
				<p class="text-xs text-muted">
					Shipped: {formatKolkataDateTime(data.order.shipped_at)}
				</p>
			{/if}
			{#if data.order.delivered_at}
				<p class="text-xs text-muted">
					Delivered: {formatKolkataDateTime(data.order.delivered_at)}
				</p>
			{/if}
		</div>

		<div class="space-y-2 rounded-md border border-stone bg-ivory p-5 text-sm">
			<h2 class="font-serif text-xl text-ink">Totals &amp; GST Summary</h2>
			<dl class="space-y-2 text-xs">
				<div class="flex justify-between">
					<dt class="text-muted">Garments Subtotal</dt>
					<dd class="text-ink">{formatInrFromPaise(data.order.subtotal_paise)}</dd>
				</div>
				<div class="flex justify-between">
					<dt class="text-muted">Shipping</dt>
					<dd class="text-ink">
						{data.order.shipping_paise === 0
							? 'Free (₹0)'
							: formatInrFromPaise(data.order.shipping_paise)}
					</dd>
				</div>
				<div class="flex justify-between">
					<dt class="text-muted">Taxable Value</dt>
					<dd class="text-ink">{formatInrFromPaise(data.order.taxable_total_paise)}</dd>
				</div>
				{#if data.order.supply_type === 'intra_state'}
					<div class="flex justify-between">
						<dt class="text-muted">CGST + SGST (included)</dt>
						<dd class="text-ink">
							{formatInrFromPaise(data.order.cgst_paise)} + {formatInrFromPaise(
								data.order.sgst_paise
							)}
						</dd>
					</div>
				{:else}
					<div class="flex justify-between">
						<dt class="text-muted">IGST (included)</dt>
						<dd class="text-ink">{formatInrFromPaise(data.order.igst_paise)}</dd>
					</div>
				{/if}
				<div class="flex justify-between border-t border-stone pt-2 text-sm font-medium text-ink">
					<dt>Grand Total</dt>
					<dd>{formatInrFromPaise(data.order.grand_total_paise)}</dd>
				</div>
			</dl>
		</div>
	</div>

	<div class="space-y-3">
		<h2 class="font-serif text-2xl text-ink">Items in Order</h2>
		<div class="overflow-x-auto rounded-md border border-stone bg-ivory">
			<table class="w-full border-collapse text-left text-sm">
				<thead>
					<tr class="border-b border-stone bg-linen/70 text-xs tracking-wider text-muted uppercase">
						<th class="px-4 py-3">Garment</th>
						<th class="px-4 py-3">HSN</th>
						<th class="px-4 py-3">Qty</th>
						<th class="px-4 py-3">GST</th>
						<th class="px-4 py-3 text-right">Line Total</th>
					</tr>
				</thead>
				<tbody class="divide-y divide-stone/60">
					{#each data.order.items as item (item.id)}
						<tr>
							<td class="px-4 py-3">
								<p class="font-medium text-ink">{item.product_title}</p>
								<p class="text-xs text-muted">
									SKU {item.sku} &bull; {item.color_name} &bull;
									{item.is_custom_size ? 'Custom Tailored' : `Size ${item.size_code}`}
								</p>
								{#if item.refunded_qty > 0}
									<p class="mt-0.5 text-[11px] font-medium text-terracotta-deep">
										Refunded {item.refunded_qty} of {item.quantity}
										{item.restocked_qty > 0 ? `(restocked ${item.restocked_qty})` : ''}
									</p>
								{/if}
								{#if item.custom_measurements}
									<p class="mt-1 text-[11px] text-muted">
										Measurements (in): Bust {item.custom_measurements.bust_in}, Waist
										{item.custom_measurements.waist_in}, Hip {item.custom_measurements.hip_in},
										Shoulder {item.custom_measurements.shoulder_in}, Sleeve
										{item.custom_measurements.sleeve_length_in}, Top
										{item.custom_measurements.top_length_in}, Bottom
										{item.custom_measurements.bottom_length_in}
									</p>
								{/if}
							</td>
							<td class="px-4 py-3 font-mono text-xs text-muted">{item.hsn_code}</td>
							<td class="px-4 py-3">{item.quantity}</td>
							<td class="px-4 py-3 text-xs text-muted">
								{formatGstRatePercent(item.gst_rate_bps)}
								({formatInrFromPaise(item.total_gst_paise)})
							</td>
							<td class="px-4 py-3 text-right font-medium text-ink">
								{formatInrFromPaise(item.line_inclusive_paise)}
							</td>
						</tr>
					{/each}
				</tbody>
			</table>
		</div>
	</div>

	{#if data.order.invoice}
		<div class="space-y-3 rounded-md border border-stone bg-linen/50 p-6 text-sm">
			<div class="flex flex-wrap items-center justify-between gap-2">
				<h2 class="font-serif text-xl text-ink">
					Tax Invoice: <span class="font-mono">{data.order.invoice.invoice_number}</span>
				</h2>
				<div class="flex flex-wrap items-center gap-3">
					<span class="text-xs text-muted">
						Issued {formatKolkataDateTime(data.order.invoice.issued_at)} (FY {data.order.invoice
							.fy_code})
					</span>
					<a
						href={resolve('/(account)/orders/[id]/invoice', { id: data.order.id })}
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-4 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
					>
						View &amp; Print Tax Invoice
					</a>
				</div>
			</div>
			<p class="text-xs text-muted">
				Seller: <strong class="text-ink">{data.order.invoice.seller_legal_name}</strong>
				{#if data.order.invoice.seller_gstin}
					&bull; GSTIN: <span class="font-mono text-ink">{data.order.invoice.seller_gstin}</span>
				{:else}
					&bull; GSTIN pending confirmation
				{/if}
			</p>
			<p class="text-xs text-muted">
				Origin: {data.order.invoice.seller_state_name} ({data.order.invoice.seller_state_code})
				&bull; Place of Supply Code: {data.order.invoice.place_of_supply_code}
			</p>
		</div>
	{/if}

	{#if creditNotes.length > 0}
		<div class="space-y-3 rounded-md border border-stone bg-linen/40 p-6 text-sm">
			<h2 class="font-serif text-xl text-ink">Issued GST Credit Notes</h2>
			<div class="space-y-3">
				{#each creditNotes as cn (cn.id)}
					<div
						class="flex flex-wrap items-center justify-between gap-3 rounded-sm border border-stone bg-ivory p-4 text-xs"
					>
						<div class="space-y-1">
							<p class="font-mono text-sm font-medium text-ink">{cn.credit_note_number}</p>
							<p class="text-muted">
								Issued {formatKolkataDateTime(cn.issued_at)} (FY {cn.fy_code}) &bull;
								{cn.reason}
							</p>
						</div>
						<div class="text-right">
							<p class="font-medium text-ink">
								Credited {formatInrFromPaise(cn.grand_total_paise)}
							</p>
							<p class="text-[11px] text-muted">
								Includes {formatInrFromPaise(cn.total_gst_paise)} GST
							</p>
						</div>
					</div>
				{/each}
			</div>
		</div>
	{/if}

	{#if data.order.payments.length > 0 || data.order.refunds.length > 0}
		<div class="space-y-3 rounded-md border border-stone bg-ivory p-5 text-xs">
			<h2 class="font-serif text-lg text-ink">Payment &amp; Refund Activity</h2>
			{#each data.order.payments as pay (pay.id)}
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
			{#each data.order.refunds as ref (ref.id)}
				<div class="flex flex-wrap items-center justify-between gap-2 text-terracotta-deep">
					<span>
						Refund ({formatRefundStatusLabel(ref.status)}): {ref.reason}
						{ref.razorpay_refund_id ? `(${ref.razorpay_refund_id})` : ''}
					</span>
					<span>{formatInrFromPaise(ref.amount_paise)}</span>
				</div>
			{/each}
		</div>
	{/if}

	<OrderReturnsSection order={data.order} settings={data.returnSettings} actionForm={form} />
</section>
