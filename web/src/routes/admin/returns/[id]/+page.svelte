<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import {
		formatReturnReasonLabel,
		formatReturnStatusLabel,
		sumReturnItemsPaise
	} from '#lib/utils/returns.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let busy = $state(false);

	let ret = $derived(data.returnRequest);
	let canModerate = $derived(data.user.permissions.includes('returns:moderate'));
	let itemsTotalPaise = $derived(ret ? sumReturnItemsPaise(ret.items) : 0);

	function resolveAdminPhotoSrc(
		returnId: string,
		photo: { id: string; signed_url?: string | null }
	): string {
		if (photo.signed_url) {
			return photo.signed_url;
		}
		return resolve('/admin/returns/[id]/photos/[photoId]', {
			id: returnId,
			photoId: photo.id
		});
	}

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
			ret ? `Return ${ret.return_number} — Studio Admin` : 'Return Review — Studio Admin'
		)}
	</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4 border-b border-stone pb-6">
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Studio Admin &bull; Return</p>
			{#if ret}
				<div class="flex flex-wrap items-center gap-3">
					<h1 class="font-mono text-2xl tracking-tight text-ink sm:text-3xl">
						{ret.return_number}
					</h1>
					<span
						class="rounded-sm border border-stone bg-linen px-3 py-1 text-xs font-medium text-ink"
					>
						{formatReturnStatusLabel(ret.status)}
					</span>
				</div>
				<p class="text-xs text-muted">
					Order
					<a
						href={resolve('/admin/orders/[id]', { id: ret.order_id })}
						class="font-mono text-ink underline underline-offset-4"
					>
						{ret.order_number}
					</a>
					&bull; Customer: <strong class="text-ink">{ret.customer_name}</strong>
					({ret.customer_email}) &bull; Submitted {formatKolkataDateTime(ret.requested_at)}
				</p>
			{/if}
		</div>

		<a
			href={resolve('/admin/returns')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; All Returns
		</a>
	</div>

	{#if !data.allowed || !ret}
		<div class="rounded-md border border-stone bg-linen/60 p-6 text-sm text-muted">
			Your current account role does not include <code>returns:read</code> permission.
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
				<h2 class="font-serif text-lg text-ink">Customer Defect Claim</h2>
				<p class="text-xs text-muted">
					Category: <strong class="text-ink">{formatReturnReasonLabel(ret.reason_category)}</strong>
				</p>
				<p class="rounded-sm border border-stone bg-linen/40 p-3 text-xs leading-relaxed text-ink">
					{ret.customer_note}
				</p>
			</div>

			<div class="space-y-2 rounded-md border border-stone bg-ivory p-5 text-sm">
				<h2 class="font-serif text-lg text-ink">Moderation &amp; Accounting Summary</h2>
				<p class="text-xs text-muted">
					Requested items value:
					<strong class="text-ink">{formatInrFromPaise(itemsTotalPaise)}</strong>
				</p>
				{#if ret.shipping_refund_paise > 0}
					<p class="text-xs text-muted">
						Shipping refund added:
						<strong class="text-ink">{formatInrFromPaise(ret.shipping_refund_paise)}</strong>
					</p>
				{/if}
				{#if ret.decided_at}
					<p class="text-xs text-muted">
						Decided: <strong class="text-ink">{formatKolkataDateTime(ret.decided_at)}</strong>
					</p>
				{/if}
				{#if ret.admin_decision_reason}
					<p class="text-xs text-ink">Reason: {ret.admin_decision_reason}</p>
				{/if}
				{#if ret.credit_note_number}
					<p class="text-xs text-terracotta-deep">
						GST Credit Note: <span class="font-mono font-medium">{ret.credit_note_number}</span>
					</p>
				{/if}
			</div>
		</div>

		<div class="space-y-4 rounded-md border border-stone bg-ivory p-6">
			<div class="space-y-1">
				<h2 class="font-serif text-xl text-ink">Private Customer Evidence Photos</h2>
				<p class="text-xs text-muted">
					Authenticated private evidence stream &mdash; never served under public <code>
						/media/*
					</code>.
				</p>
			</div>

			<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
				{#each ret.photos as photo, idx (photo.id)}
					<figure class="overflow-hidden rounded-sm border border-stone bg-linen/30">
						<img
							src={resolveAdminPhotoSrc(ret.id, photo)}
							alt={`Customer evidence ${idx + 1} for ${ret.return_number}`}
							loading="lazy"
							class="h-64 w-full object-cover"
						/>
						<figcaption class="border-t border-stone px-3 py-2 text-[11px] text-muted">
							Photo {idx + 1} &bull; {photo.content_type} &bull;
							{Math.max(1, Math.round(photo.byte_size / 1024))} KB
						</figcaption>
					</figure>
				{/each}
			</div>
		</div>

		<div class="space-y-3 rounded-md border border-stone bg-ivory p-6">
			<h2 class="font-serif text-xl text-ink">Items in This Return</h2>
			<div class="overflow-x-auto">
				<table class="w-full text-left text-xs">
					<thead class="border-b border-stone text-muted uppercase">
						<tr>
							<th class="px-3 py-2">SKU</th>
							<th class="px-3 py-2">Garment</th>
							<th class="px-3 py-2">Qty</th>
							<th class="px-3 py-2">Restocked</th>
							<th class="px-3 py-2">Line Refund</th>
						</tr>
					</thead>
					<tbody class="divide-y divide-stone/60">
						{#each ret.items as item (item.id)}
							<tr>
								<td class="px-3 py-3 font-mono text-ink">{item.sku}</td>
								<td class="px-3 py-3 text-ink">
									{item.product_title} ({item.color_name}, {item.size_code})
									{#if item.is_custom_size}
										<span class="ml-1.5 rounded-sm bg-linen px-1.5 py-0.5 text-[11px] text-muted">
											Custom Tailored
										</span>
									{/if}
								</td>
								<td class="px-3 py-3 text-ink">{item.quantity}</td>
								<td class="px-3 py-3 text-muted">
									{#if item.is_custom_size}
										Custom (never restocked)
									{:else}
										{item.restock_qty}
									{/if}
								</td>
								<td class="px-3 py-3 font-medium text-ink">
									{formatInrFromPaise(item.line_total_paise)}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>

		{#if ret.status === 'requested' && canModerate}
			<div class="grid gap-6 lg:grid-cols-2">
				<form
					method="POST"
					action="?/approve"
					class="space-y-4 rounded-md border border-stone bg-ivory p-6"
					{@attach enhance(handleSubmit)}
				>
					<h2 class="font-serif text-xl text-ink">Approve &amp; Issue Refund</h2>
					<p class="text-xs text-muted">
						Approving creates a Razorpay refund for the returned items and issues a GST Credit Note.
						Stock is only returned to inventory if you explicitly opt in below for ready-size
						garments (never restock torn/damaged goods or custom-tailored pieces).
					</p>

					<div class="space-y-2">
						<p class="text-xs tracking-wider text-muted uppercase">
							Optional Ready-Stock Restock Decisions (Off by Default)
						</p>
						{#each ret.items as item (item.id)}
							<div class="rounded-sm border border-stone bg-linen/30 px-3 py-2.5 text-xs">
								{#if item.is_custom_size}
									<p class="text-muted">
										<span class="font-mono text-ink">{item.sku}</span> &mdash; Custom tailored (cannot
										be restocked into ready inventory)
									</p>
								{:else}
									<label class="inline-flex min-h-9 cursor-pointer items-center gap-2.5 text-ink">
										<input
											type="checkbox"
											name={`restock_item_${item.order_item_id}`}
											checked={false}
											disabled={busy}
											class="size-4 accent-ink"
										/>
										<span>
											Restock {item.quantity} unit(s) of
											<strong class="font-mono">{item.sku}</strong> ({item.color_name}, {item.size_code})
										</span>
									</label>
								{/if}
							</div>
						{/each}
					</div>

					<div class="space-y-1.5">
						<label
							for="ret-shipping-refund"
							class="block text-xs tracking-wider text-muted uppercase"
						>
							Optional Shipping Refund (Rs)
						</label>
						<input
							id="ret-shipping-refund"
							name="shipping_refund_rupees"
							value="0"
							disabled={busy}
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
						/>
					</div>

					<div class="space-y-1.5">
						<label
							for="ret-approve-reason"
							class="block text-xs tracking-wider text-muted uppercase"
						>
							Approval / Quality Note
						</label>
						<input
							id="ret-approve-reason"
							name="reason"
							required
							minlength="3"
							maxlength="500"
							disabled={busy}
							placeholder="Verified seam tear in photos; damaged garment discarded"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
						/>
					</div>

					<button
						type="submit"
						disabled={busy}
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep disabled:opacity-60"
					>
						Approve, Refund &amp; Issue Credit Note
					</button>
				</form>

				<form
					method="POST"
					action="?/reject"
					class="space-y-4 rounded-md border border-terracotta/40 bg-terracotta/5 p-6"
					{@attach enhance(handleSubmit)}
				>
					<h2 class="font-serif text-xl text-terracotta-deep">Reject Return Request</h2>
					<p class="text-xs text-muted">
						Rejecting requires a clear written reason, which is emailed to the customer and logged
						in the audit trail.
					</p>

					<div class="space-y-1.5">
						<label
							for="ret-reject-reason"
							class="block text-xs tracking-wider text-muted uppercase"
						>
							Mandatory Rejection Reason
						</label>
						<textarea
							id="ret-reject-reason"
							name="reason"
							required
							minlength="5"
							maxlength="500"
							rows="4"
							disabled={busy}
							placeholder="Submitted photos do not show a manufacturing defect or torn seam."
							class="w-full rounded-sm border border-stone bg-ivory px-3 py-2.5 text-sm text-ink"
						></textarea>
					</div>

					<button
						type="submit"
						disabled={busy}
						class="inline-flex min-h-11 items-center rounded-sm border border-terracotta-deep px-5 text-xs font-medium tracking-wider text-terracotta-deep uppercase hover:bg-terracotta-deep hover:text-ivory disabled:opacity-60"
					>
						Reject Return Request
					</button>
				</form>
			</div>
		{/if}
	{/if}
</section>
