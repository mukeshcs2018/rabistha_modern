<script lang="ts">
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import { formatGstRatePercent } from '#lib/utils/tax.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let inv = $derived(data.order.invoice);
	let creditNotes = $derived(data.order.credit_notes ?? []);
</script>

<svelte:head>
	<title>
		{formatPageTitle(
			inv ? `Tax Invoice ${inv.invoice_number}` : `Order ${data.order.order_number} Invoice`
		)}
	</title>
</svelte:head>

<section
	class="mx-auto max-w-4xl space-y-8 px-6 py-10 sm:px-8 print:max-w-none print:px-0 print:py-2"
>
	<div class="flex flex-wrap items-center justify-between gap-3 print:hidden">
		<a
			href={resolve('/(account)/orders/[id]', { id: data.order.id })}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; Back to Order
		</a>
		{#if inv}
			<button
				type="button"
				onclick={() => window.print()}
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
			>
				Print / Save PDF
			</button>
		{/if}
	</div>

	{#if !inv}
		<div class="rounded-md border border-stone bg-linen/50 p-6 text-sm">
			<h1 class="font-serif text-2xl text-ink">Tax Invoice Not Yet Issued</h1>
			<p class="mt-2 text-muted">
				GST tax invoices are issued only after payment is captured for order
				<span class="font-mono text-ink">{data.order.order_number}</span> (current status:
				{data.order.status}).
			</p>
		</div>
	{:else}
		<article
			class="space-y-6 rounded-md border border-stone bg-ivory p-8 text-sm print:border-0 print:p-0"
		>
			<header class="flex flex-wrap items-start justify-between gap-4 border-b border-stone pb-6">
				<div class="space-y-1">
					<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Tax Invoice</p>
					<h1 class="font-serif text-2xl tracking-tight text-ink">{inv.seller_legal_name}</h1>
					<p class="max-w-md text-xs text-muted">{inv.seller_address}</p>
					<p class="text-xs text-muted">
						State: {inv.seller_state_name} ({inv.seller_state_code}) &bull;
						{#if inv.seller_gstin}
							GSTIN: <span class="font-mono text-ink">{inv.seller_gstin}</span>
						{:else}
							GSTIN: Pending registration confirmation
						{/if}
					</p>
				</div>

				<div class="space-y-1 text-right text-xs">
					<p class="text-muted uppercase">Invoice Number</p>
					<p class="font-mono text-lg font-medium text-ink">{inv.invoice_number}</p>
					<p class="text-muted">
						Order: <span class="font-mono text-ink">{data.order.order_number}</span>
					</p>
					<p class="text-muted">Issued: {formatKolkataDateTime(inv.issued_at)}</p>
					<p class="text-muted">Financial Year: {inv.fy_code}</p>
				</div>
			</header>

			<div class="grid gap-6 border-b border-stone pb-6 sm:grid-cols-2">
				<div class="space-y-1">
					<p class="text-xs tracking-wider text-muted uppercase">Billed &amp; Delivered To</p>
					<p class="font-medium text-ink">{inv.buyer_name}</p>
					<p class="text-xs text-muted">{inv.delivery_address_text}</p>
				</div>
				<div class="space-y-1 sm:text-right">
					<p class="text-xs tracking-wider text-muted uppercase">Place of Supply</p>
					<p class="font-medium text-ink">
						State Code {inv.place_of_supply_code} &bull;
						{inv.supply_type === 'intra_state' ? 'Intra-State (CGST + SGST)' : 'Inter-State (IGST)'}
					</p>
					<p class="text-xs text-muted">All garment prices shown inclusive of GST.</p>
				</div>
			</div>

			<div class="overflow-x-auto">
				<table class="w-full border-collapse text-left text-xs">
					<thead>
						<tr
							class="border-b border-stone bg-linen/70 text-[11px] tracking-wider text-muted uppercase"
						>
							<th class="px-3 py-2.5">Description</th>
							<th class="px-3 py-2.5">HSN</th>
							<th class="px-3 py-2.5 text-right">Qty</th>
							<th class="px-3 py-2.5 text-right">Taxable</th>
							<th class="px-3 py-2.5 text-right">Rate</th>
							{#if inv.supply_type === 'intra_state'}
								<th class="px-3 py-2.5 text-right">CGST</th>
								<th class="px-3 py-2.5 text-right">SGST</th>
							{:else}
								<th class="px-3 py-2.5 text-right">IGST</th>
							{/if}
							<th class="px-3 py-2.5 text-right">Total</th>
						</tr>
					</thead>
					<tbody class="divide-y divide-stone/60">
						{#each inv.line_items ?? [] as line, idx (`${line.sku}-${idx}`)}
							<tr>
								<td class="px-3 py-3">
									<p class="font-medium text-ink">{line.title}</p>
									<p class="font-mono text-[11px] text-muted">
										{line.sku}
										{line.is_custom_size ? ' • Custom Tailored' : ''}
									</p>
								</td>
								<td class="px-3 py-3 font-mono text-muted">{line.hsn_code}</td>
								<td class="px-3 py-3 text-right">{line.quantity}</td>
								<td class="px-3 py-3 text-right">{formatInrFromPaise(line.taxable_value_paise)}</td>
								<td class="px-3 py-3 text-right">{formatGstRatePercent(line.gst_rate_bps)}</td>
								{#if inv.supply_type === 'intra_state'}
									<td class="px-3 py-3 text-right">{formatInrFromPaise(line.cgst_paise)}</td>
									<td class="px-3 py-3 text-right">{formatInrFromPaise(line.sgst_paise)}</td>
								{:else}
									<td class="px-3 py-3 text-right">{formatInrFromPaise(line.igst_paise)}</td>
								{/if}
								<td class="px-3 py-3 text-right font-medium text-ink">
									{formatInrFromPaise(line.line_inclusive_paise)}
								</td>
							</tr>
						{/each}
						{#if data.order.shipping_paise > 0}
							<tr>
								<td class="px-3 py-3">
									<p class="font-medium text-ink">Shipping &amp; Handling</p>
								</td>
								<td class="px-3 py-3 font-mono text-muted">9968</td>
								<td class="px-3 py-3 text-right">1</td>
								<td class="px-3 py-3 text-right">
									{formatInrFromPaise(data.order.shipping_taxable_paise)}
								</td>
								<td class="px-3 py-3 text-right">&mdash;</td>
								{#if inv.supply_type === 'intra_state'}
									<td class="px-3 py-3 text-right">
										{formatInrFromPaise(Math.floor(data.order.shipping_gst_paise / 2))}
									</td>
									<td class="px-3 py-3 text-right">
										{formatInrFromPaise(
											data.order.shipping_gst_paise - Math.floor(data.order.shipping_gst_paise / 2)
										)}
									</td>
								{:else}
									<td class="px-3 py-3 text-right">
										{formatInrFromPaise(data.order.shipping_gst_paise)}
									</td>
								{/if}
								<td class="px-3 py-3 text-right font-medium text-ink">
									{formatInrFromPaise(data.order.shipping_paise)}
								</td>
							</tr>
						{/if}
					</tbody>
				</table>
			</div>

			<div class="flex flex-col items-end gap-1.5 border-t border-stone pt-4 text-xs">
				<div class="flex w-full max-w-xs justify-between">
					<span class="text-muted">Total Taxable Value</span>
					<span class="text-ink">{formatInrFromPaise(inv.taxable_total_paise)}</span>
				</div>
				{#if inv.supply_type === 'intra_state'}
					<div class="flex w-full max-w-xs justify-between">
						<span class="text-muted">CGST</span>
						<span class="text-ink">{formatInrFromPaise(inv.cgst_paise)}</span>
					</div>
					<div class="flex w-full max-w-xs justify-between">
						<span class="text-muted">SGST</span>
						<span class="text-ink">{formatInrFromPaise(inv.sgst_paise)}</span>
					</div>
				{:else}
					<div class="flex w-full max-w-xs justify-between">
						<span class="text-muted">IGST</span>
						<span class="text-ink">{formatInrFromPaise(inv.igst_paise)}</span>
					</div>
				{/if}
				<div
					class="flex w-full max-w-xs justify-between border-t border-stone pt-2 text-sm font-semibold text-ink"
				>
					<span>Invoice Grand Total</span>
					<span>{formatInrFromPaise(inv.grand_total_paise)}</span>
				</div>
			</div>

			<footer class="border-t border-stone/60 pt-4 text-[11px] text-muted">
				<p>
					Authorized Signatory &mdash; {inv.seller_legal_name}. This is a computer-generated GST Tax
					Invoice. Original tax invoices are immutable; any approved refunds issue separate credit
					notes below.
				</p>
			</footer>
		</article>

		{#each creditNotes as cn (cn.id)}
			<article
				class="space-y-5 rounded-md border border-stone bg-ivory p-8 text-sm print:break-inside-avoid print:border print:p-4"
			>
				<header class="flex flex-wrap items-start justify-between gap-4 border-b border-stone pb-4">
					<div class="space-y-1">
						<p class="text-xs tracking-[0.22em] text-terracotta uppercase">GST Credit Note</p>
						<h2 class="font-serif text-xl text-ink">{cn.credit_note_number}</h2>
						<p class="text-xs text-muted">
							Against Tax Invoice <span class="font-mono text-ink">{inv.invoice_number}</span>
						</p>
					</div>
					<div class="space-y-1 text-right text-xs">
						<p class="text-muted">Issued: {formatKolkataDateTime(cn.issued_at)}</p>
						<p class="text-muted">Financial Year: {cn.fy_code}</p>
						<p class="text-ink">Reason: {cn.reason}</p>
					</div>
				</header>

				<div class="overflow-x-auto">
					<table class="w-full border-collapse text-left text-xs">
						<thead>
							<tr
								class="border-b border-stone bg-linen/70 text-[11px] tracking-wider text-muted uppercase"
							>
								<th class="px-3 py-2">Credited Item</th>
								<th class="px-3 py-2">HSN</th>
								<th class="px-3 py-2 text-right">Qty</th>
								<th class="px-3 py-2 text-right">Taxable</th>
								{#if cn.supply_type === 'intra_state'}
									<th class="px-3 py-2 text-right">CGST</th>
									<th class="px-3 py-2 text-right">SGST</th>
								{:else}
									<th class="px-3 py-2 text-right">IGST</th>
								{/if}
								<th class="px-3 py-2 text-right">Credited Total</th>
							</tr>
						</thead>
						<tbody class="divide-y divide-stone/60">
							{#each cn.line_items ?? [] as line, idx (`${cn.id}-${idx}`)}
								<tr>
									<td class="px-3 py-2.5">
										<p class="font-medium text-ink">{line.title}</p>
										<p class="font-mono text-[11px] text-muted">{line.sku}</p>
									</td>
									<td class="px-3 py-2.5 font-mono text-muted">{line.hsn_code}</td>
									<td class="px-3 py-2.5 text-right">{line.quantity}</td>
									<td class="px-3 py-2.5 text-right">
										{formatInrFromPaise(line.taxable_value_paise)}
									</td>
									{#if cn.supply_type === 'intra_state'}
										<td class="px-3 py-2.5 text-right">{formatInrFromPaise(line.cgst_paise)}</td>
										<td class="px-3 py-2.5 text-right">{formatInrFromPaise(line.sgst_paise)}</td>
									{:else}
										<td class="px-3 py-2.5 text-right">{formatInrFromPaise(line.igst_paise)}</td>
									{/if}
									<td class="px-3 py-2.5 text-right font-medium text-ink">
										{formatInrFromPaise(line.line_inclusive_paise)}
									</td>
								</tr>
							{/each}
						</tbody>
					</table>
				</div>

				<div class="flex flex-col items-end gap-1 border-t border-stone pt-3 text-xs">
					<div class="flex w-full max-w-xs justify-between">
						<span class="text-muted">Taxable Credited</span>
						<span class="text-ink">{formatInrFromPaise(cn.taxable_total_paise)}</span>
					</div>
					<div class="flex w-full max-w-xs justify-between">
						<span class="text-muted">Total GST Credited</span>
						<span class="text-ink">{formatInrFromPaise(cn.total_gst_paise)}</span>
					</div>
					<div class="flex w-full max-w-xs justify-between font-semibold text-ink">
						<span>Total Credit Note Amount</span>
						<span>{formatInrFromPaise(cn.grand_total_paise)}</span>
					</div>
				</div>
			</article>
		{/each}
	{/if}
</section>
