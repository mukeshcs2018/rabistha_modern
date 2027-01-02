<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import { formatReturnReasonLabel, formatReturnStatusLabel } from '#lib/utils/returns.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let busy = $state(false);
	let canModerate = $derived(data.user.permissions.includes('returns:moderate'));

	const handleSubmit: SubmitFunction = () => {
		busy = true;
		return async ({ update }) => {
			busy = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Customer Returns — Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="space-y-2">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Studio Admin</p>
		<h1 class="font-serif text-3xl tracking-tight text-ink">
			Defective &amp; Torn Return Moderation
		</h1>
		<p class="text-sm text-muted">
			Review private evidence photos, approve Razorpay refunds &amp; GST credit notes with explicit
			ready-stock restock decisions, or reject ineligible claims with a reason.
		</p>
	</div>

	{#if !data.allowed}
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

		{#if data.settings}
			<form
				method="POST"
				action="?/updateSettings"
				class="grid gap-4 rounded-md border border-stone bg-linen/40 p-5 sm:grid-cols-[1fr_1fr_1fr_auto] sm:items-end"
				{@attach enhance(handleSubmit)}
			>
				<div class="space-y-1.5">
					<label for="ret-window-days" class="block text-xs tracking-wider text-muted uppercase">
						Return Window (Days After Delivery)
					</label>
					<input
						id="ret-window-days"
						name="return_window_days"
						type="number"
						min="1"
						max="30"
						required
						disabled={!canModerate || busy}
						value={data.settings.return_window_days}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="ret-max-photos" class="block text-xs tracking-wider text-muted uppercase">
						Max Evidence Photos (1–10)
					</label>
					<input
						id="ret-max-photos"
						name="max_photos_per_return"
						type="number"
						min="1"
						max="10"
						required
						disabled={!canModerate || busy}
						value={data.settings.max_photos_per_return}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="text-xs text-muted">
					<p>
						Private photo storage: <strong class="font-mono text-ink">
							{data.settings.private_storage_mode}
						</strong>
					</p>
					<p>Updated {formatKolkataDateTime(data.settings.updated_at)}</p>
				</div>

				{#if canModerate}
					<button
						type="submit"
						disabled={busy}
						class="inline-flex min-h-11 items-center justify-center rounded-sm border border-ink px-5 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory disabled:opacity-60"
					>
						Save Policy
					</button>
				{/if}
			</form>
		{/if}

		<form
			method="GET"
			action={resolve('/admin/returns')}
			class="grid gap-4 rounded-md border border-stone bg-linen/50 p-5 sm:grid-cols-[1.5fr_1fr_auto]"
		>
			<div class="space-y-1.5">
				<label for="filter-ret-q" class="block text-xs tracking-wider text-muted uppercase">
					Return #, Order #, Customer Name or Email
				</label>
				<input
					id="filter-ret-q"
					name="q"
					type="search"
					value={data.filters.q}
					placeholder="RET-2027..."
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				/>
			</div>

			<div class="space-y-1.5">
				<label for="filter-ret-status" class="block text-xs tracking-wider text-muted uppercase">
					Status
				</label>
				<select
					id="filter-ret-status"
					name="status"
					value={data.filters.status}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				>
					<option value="">All statuses</option>
					<option value="requested">requested (Pending Review)</option>
					<option value="approved">approved (Refund Initiated)</option>
					<option value="completed">completed (Refunded)</option>
					<option value="rejected">rejected</option>
				</select>
			</div>

			<div class="flex items-end">
				<button
					type="submit"
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
				>
					Filter Queue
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

		{#if data.returns.length === 0}
			<div class="rounded-md border border-stone bg-linen/40 p-10 text-center text-sm text-muted">
				No return requests match the selected filter.
			</div>
		{:else}
			<div class="space-y-3">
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
								{ret.customer_name} ({ret.customer_email}) &bull;
								{formatReturnReasonLabel(ret.reason_category)}
							</p>
							<p class="text-xs text-muted">
								{ret.item_count}
								{ret.item_count === 1 ? 'item' : 'items'} &bull;
								{ret.photo_count} private {ret.photo_count === 1 ? 'photo' : 'photos'} &bull; Requested
								{formatKolkataDateTime(ret.requested_at)}
							</p>
						</div>

						<a
							href={resolve('/admin/returns/[id]', { id: ret.id })}
							class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
						>
							Review Evidence
						</a>
					</article>
				{/each}
			</div>

			{#if data.nextCursor}
				<form method="GET" action={resolve('/admin/returns')} class="flex justify-center pt-4">
					<input type="hidden" name="cursor" value={data.nextCursor} />
					{#if data.filters.status}
						<input type="hidden" name="status" value={data.filters.status} />
					{/if}
					{#if data.filters.q}
						<input type="hidden" name="q" value={data.filters.q} />
					{/if}
					<button
						type="submit"
						class="inline-flex min-h-11 items-center rounded-sm border border-ink px-6 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
					>
						Load More Returns
					</button>
				</form>
			{/if}
		{/if}
	{/if}
</section>
