<script lang="ts">
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import {
		formatReturnReasonLabel,
		formatReturnStatusLabel,
		sumReturnItemsPaise
	} from '#lib/utils/returns.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let ret = $derived(data.returnRequest);
	let itemsTotalPaise = $derived(sumReturnItemsPaise(ret.items));
	let totalRefundWithShippingPaise = $derived(itemsTotalPaise + ret.shipping_refund_paise);

	function resolvePhotoSrc(photo: { id: string; signed_url?: string | null }): string {
		if (photo.signed_url) {
			return photo.signed_url;
		}
		return resolve('/(account)/account/returns/[id]/photos/[photoId]', {
			id: ret.id,
			photoId: photo.id
		});
	}
</script>

<svelte:head>
	<title>{formatPageTitle(`Return ${ret.return_number}`)}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4 border-b border-stone pb-6">
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Return Request</p>
			<div class="flex flex-wrap items-center gap-3">
				<h1 class="font-mono text-2xl tracking-tight text-ink sm:text-3xl">{ret.return_number}</h1>
				<span
					class="rounded-sm border border-stone bg-linen px-3 py-1 text-xs font-medium text-ink"
				>
					{formatReturnStatusLabel(ret.status)}
				</span>
			</div>
			<p class="text-xs text-muted">
				Order
				<a
					href={resolve('/(account)/orders/[id]', { id: ret.order_id })}
					class="font-mono text-ink underline underline-offset-4"
				>
					{ret.order_number}
				</a>
				&bull; Submitted {formatKolkataDateTime(ret.requested_at)}
			</p>
		</div>

		<a
			href={resolve('/(account)/account/returns')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; All Returns
		</a>
	</div>

	{#if data.submitted}
		<div role="status" class="rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink">
			Return request submitted. Our atelier quality team will review your photos and update you by
			email.
		</div>
	{/if}

	<div class="grid gap-6 md:grid-cols-2">
		<div class="space-y-2 rounded-md border border-stone bg-ivory p-5 text-sm">
			<h2 class="font-serif text-lg text-ink">Issue Details</h2>
			<p class="text-xs text-muted">
				Category: <strong class="text-ink">{formatReturnReasonLabel(ret.reason_category)}</strong>
			</p>
			<p class="rounded-sm border border-stone bg-linen/40 p-3 text-xs leading-relaxed text-ink">
				{ret.customer_note}
			</p>
		</div>

		<div class="space-y-2 rounded-md border border-stone bg-ivory p-5 text-sm">
			<h2 class="font-serif text-lg text-ink">Review &amp; Refund Status</h2>
			{#if ret.decided_at}
				<p class="text-xs text-muted">
					Reviewed: <strong class="text-ink">{formatKolkataDateTime(ret.decided_at)}</strong>
				</p>
			{/if}
			{#if ret.admin_decision_reason}
				<p class="text-xs text-ink">Decision note: {ret.admin_decision_reason}</p>
			{/if}
			{#if ret.status === 'approved' || ret.status === 'completed'}
				<p class="text-xs text-ink">
					Refund value:
					<strong>{formatInrFromPaise(totalRefundWithShippingPaise)}</strong>
					{#if ret.shipping_refund_paise > 0}
						(includes {formatInrFromPaise(ret.shipping_refund_paise)} shipping)
					{/if}
				</p>
				{#if ret.credit_note_number}
					<p class="text-xs text-terracotta-deep">
						GST Credit Note: <span class="font-mono font-medium">{ret.credit_note_number}</span>
					</p>
				{/if}
				{#if ret.completed_at}
					<p class="text-xs text-muted">
						Refund completed {formatKolkataDateTime(ret.completed_at)}.
					</p>
				{/if}
			{:else if ret.status === 'requested'}
				<p class="text-xs text-muted">
					Pending review by our quality team. No refund has been initiated yet.
				</p>
			{/if}
		</div>
	</div>

	<div class="space-y-3 rounded-md border border-stone bg-ivory p-6">
		<h2 class="font-serif text-xl text-ink">Garments Covered</h2>
		<div class="space-y-3">
			{#each ret.items as item (item.id)}
				<div
					class="flex flex-wrap items-center justify-between gap-3 rounded-sm border border-stone bg-linen/30 px-4 py-3 text-xs"
				>
					<div>
						<p class="font-medium text-ink">
							{item.product_title} ({item.color_name}, {item.size_code})
						</p>
						<p class="text-muted">
							SKU: <span class="font-mono">{item.sku}</span> &bull; Qty {item.quantity} &bull;
							{formatInrFromPaise(item.unit_inclusive_paise)} each
							{#if item.is_custom_size}
								&bull; Custom tailored
							{/if}
						</p>
					</div>
					<p class="font-serif text-base font-medium text-ink">
						{formatInrFromPaise(item.line_total_paise)}
					</p>
				</div>
			{/each}
		</div>
	</div>

	<div class="space-y-4 rounded-md border border-stone bg-ivory p-6">
		<div class="space-y-1">
			<h2 class="font-serif text-xl text-ink">Private Evidence Photos</h2>
			<p class="text-xs text-muted">
				Visible only to you and authorized Rabistha staff for quality inspection.
			</p>
		</div>

		<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
			{#each ret.photos as photo, idx (photo.id)}
				<figure class="overflow-hidden rounded-sm border border-stone bg-linen/30">
					<img
						src={resolvePhotoSrc(photo)}
						alt={`Evidence photo ${idx + 1} for ${ret.return_number}`}
						loading="lazy"
						class="h-60 w-full object-cover"
					/>
					<figcaption class="border-t border-stone px-3 py-2 text-[11px] text-muted">
						Photo {idx + 1} &bull; {photo.content_type} &bull;
						{Math.max(1, Math.round(photo.byte_size / 1024))} KB
					</figcaption>
				</figure>
			{/each}
		</div>
	</div>
</section>
