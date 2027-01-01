<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let saving = $state(false);

	const BULK_CSV_PLACEHOLDER =
		'302019,Jaipur,Rajasthan,local\n400050,Mumbai,Maharashtra,metro\n793001,Shillong,Meghalaya,remote_northeast';

	function paiseToInput(paise: number | null | undefined): string {
		if (paise == null) return '';
		const rupees = paise / 100;
		return Number.isInteger(rupees) ? String(rupees) : rupees.toFixed(2);
	}

	let zoneMapJson = $derived(
		JSON.stringify((data.overview?.zones ?? []).map((z) => [z.zone_code, z.id]))
	);

	const handleSubmit: SubmitFunction = () => {
		saving = true;
		return async ({ update }) => {
			saving = false;
			await update({ reset: false });
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Shipping — Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-6xl space-y-10 px-6 py-12 sm:px-8">
	<div class="space-y-2 border-b border-stone pb-6">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Fulfilment Configuration</p>
		<h1 class="font-serif text-3xl tracking-tight text-ink">
			Shipping Zones, Pincodes &amp; Rates
		</h1>
		<p class="text-sm text-muted">
			Configure your dispatch pincode, volumetric divisor, free-shipping threshold, courier slab
			rates, and serviceable/blocked Indian pincodes dynamically.
		</p>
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

	{#if data.overview}
		<form
			method="POST"
			action="?/updateSettings"
			{@attach enhance(handleSubmit)}
			class="space-y-5 rounded-md border border-stone bg-linen/60 p-6"
		>
			<div class="flex flex-wrap items-center justify-between gap-2">
				<h2 class="font-serif text-2xl text-ink">Store Shipping Settings</h2>
				<span class="text-xs text-muted">
					Updated {formatKolkataDateTime(data.overview.settings.updated_at)}
				</span>
			</div>

			<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-4">
				<div class="space-y-1.5">
					<label for="ship-origin-pin" class="block text-xs tracking-wider text-muted uppercase">
						Dispatch pincode
					</label>
					<input
						id="ship-origin-pin"
						name="origin_pincode"
						type="text"
						maxlength="6"
						required
						disabled={!data.canWrite}
						value={data.overview.settings.origin_pincode}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="ship-origin-label" class="block text-xs tracking-wider text-muted uppercase">
						Origin label
					</label>
					<input
						id="ship-origin-label"
						name="origin_label"
						type="text"
						maxlength="100"
						required
						disabled={!data.canWrite}
						value={data.overview.settings.origin_label}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="ship-divisor" class="block text-xs tracking-wider text-muted uppercase">
						Volumetric divisor (cm&sup3;/kg)
					</label>
					<input
						id="ship-divisor"
						name="volumetric_divisor"
						type="number"
						min="1000"
						max="20000"
						required
						disabled={!data.canWrite}
						value={data.overview.settings.volumetric_divisor}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="ship-threshold" class="block text-xs tracking-wider text-muted uppercase">
						Free shipping threshold (INR)
					</label>
					<input
						id="ship-threshold"
						name="free_shipping_threshold_inr"
						type="text"
						required
						disabled={!data.canWrite}
						value={paiseToInput(data.overview.settings.free_shipping_threshold_paise)}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
					<p class="text-[11px] text-muted">
						Set to 0 while Free Shipping is checked for ₹0 storewide shipping.
					</p>
				</div>
			</div>

			<div class="flex flex-wrap items-center justify-between gap-4">
				<label class="inline-flex min-h-11 items-center gap-2.5 text-sm text-ink">
					<input
						type="checkbox"
						name="free_shipping_enabled"
						checked={data.overview.settings.free_shipping_enabled}
						disabled={!data.canWrite}
						class="h-4 w-4 rounded-sm border-stone"
					/>
					<span>Enable storewide free-shipping threshold</span>
				</label>

				{#if data.canWrite}
					<button
						type="submit"
						disabled={saving}
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep disabled:opacity-60"
					>
						Save Settings
					</button>
				{/if}
			</div>
		</form>

		<div class="space-y-6">
			<h2 class="font-serif text-2xl text-ink">Courier Zones &amp; 500 g Slab Rates</h2>
			<div class="grid gap-4 md:grid-cols-2">
				{#each data.overview.zones as zone (zone.id)}
					<form
						method="POST"
						action="?/updateZone"
						{@attach enhance(handleSubmit)}
						class="space-y-4 rounded-md border border-stone bg-ivory p-5"
					>
						<input type="hidden" name="zone_id" value={zone.id} />

						<div class="flex items-start justify-between gap-3">
							<div>
								<p class="text-xs tracking-wider text-muted uppercase">
									Code: <code>{zone.zone_code}</code>
								</p>
								<h3 class="font-serif text-lg text-ink">{zone.zone_name}</h3>
							</div>
							<span class="text-xs text-muted">
								Base {formatInrFromPaise(zone.base_500g_paise)} + {formatInrFromPaise(
									zone.extra_500g_paise
								)} / 500g
							</span>
						</div>

						<div class="grid gap-3 sm:grid-cols-2">
							<div class="space-y-1 sm:col-span-2">
								<label
									for={`zname-${zone.id}`}
									class="block text-[11px] tracking-wider text-muted uppercase"
								>
									Zone name
								</label>
								<input
									id={`zname-${zone.id}`}
									name="zone_name"
									type="text"
									required
									disabled={!data.canWrite}
									value={zone.zone_name}
									class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
								/>
							</div>

							<div class="space-y-1">
								<label
									for={`zbase-${zone.id}`}
									class="block text-[11px] tracking-wider text-muted uppercase"
								>
									First 500 g (INR)
								</label>
								<input
									id={`zbase-${zone.id}`}
									name="base_500g_inr"
									type="text"
									required
									disabled={!data.canWrite}
									value={paiseToInput(zone.base_500g_paise)}
									class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
								/>
							</div>

							<div class="space-y-1">
								<label
									for={`zextra-${zone.id}`}
									class="block text-[11px] tracking-wider text-muted uppercase"
								>
									Extra 500 g (INR)
								</label>
								<input
									id={`zextra-${zone.id}`}
									name="extra_500g_inr"
									type="text"
									required
									disabled={!data.canWrite}
									value={paiseToInput(zone.extra_500g_paise)}
									class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
								/>
							</div>

							<div class="space-y-1">
								<label
									for={`zmin-${zone.id}`}
									class="block text-[11px] tracking-wider text-muted uppercase"
								>
									Min days
								</label>
								<input
									id={`zmin-${zone.id}`}
									name="min_delivery_days"
									type="number"
									min="1"
									max="30"
									required
									disabled={!data.canWrite}
									value={zone.min_delivery_days}
									class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
								/>
							</div>

							<div class="space-y-1">
								<label
									for={`zmax-${zone.id}`}
									class="block text-[11px] tracking-wider text-muted uppercase"
								>
									Max days
								</label>
								<input
									id={`zmax-${zone.id}`}
									name="max_delivery_days"
									type="number"
									min="1"
									max="30"
									required
									disabled={!data.canWrite}
									value={zone.max_delivery_days}
									class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
								/>
							</div>

							<div class="space-y-1 sm:col-span-2">
								<label
									for={`zthresh-${zone.id}`}
									class="block text-[11px] tracking-wider text-muted uppercase"
								>
									Zone free-shipping threshold override (INR, blank = inherit store setting)
								</label>
								<input
									id={`zthresh-${zone.id}`}
									name="free_shipping_threshold_inr"
									type="text"
									disabled={!data.canWrite}
									value={paiseToInput(zone.free_shipping_threshold_paise)}
									placeholder="Inherit store threshold"
									class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
								/>
							</div>
						</div>

						<div class="flex items-center justify-between gap-3 pt-1">
							<label class="inline-flex min-h-11 items-center gap-2 text-xs text-ink">
								<input
									type="checkbox"
									name="is_active"
									checked={zone.is_active}
									disabled={!data.canWrite}
									class="h-4 w-4"
								/>
								<span>Active</span>
							</label>

							{#if data.canWrite}
								<button
									type="submit"
									disabled={saving}
									class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
								>
									Update Zone
								</button>
							{/if}
						</div>
					</form>
				{/each}
			</div>

			{#if data.canWrite}
				<form
					method="POST"
					action="?/createZone"
					{@attach enhance(handleSubmit)}
					class="space-y-4 rounded-md border border-stone bg-linen/50 p-5"
				>
					<h3 class="font-serif text-lg text-ink">Add New Zone</h3>
					<div class="grid gap-3 sm:grid-cols-3 lg:grid-cols-6">
						<input
							name="zone_code"
							type="text"
							required
							placeholder="code (e.g. north_express)"
							aria-label="New zone code"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="zone_name"
							type="text"
							required
							placeholder="Display name"
							aria-label="New zone name"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="base_500g_inr"
							type="text"
							value="0"
							aria-label="First 500g INR"
							placeholder="Base 500g INR"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="extra_500g_inr"
							type="text"
							value="0"
							aria-label="Extra 500g INR"
							placeholder="Extra 500g INR"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="min_delivery_days"
							type="number"
							min="1"
							max="30"
							value="3"
							aria-label="Min days"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="max_delivery_days"
							type="number"
							min="1"
							max="30"
							value="5"
							aria-label="Max days"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
					</div>
					<div class="flex items-center justify-between gap-4">
						<label class="inline-flex min-h-11 items-center gap-2 text-xs text-ink">
							<input type="checkbox" name="is_active" checked class="h-4 w-4" />
							<span>Zone active immediately</span>
						</label>
						<button
							type="submit"
							disabled={saving}
							class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
						>
							Create Zone
						</button>
					</div>
				</form>
			{/if}
		</div>

		<div class="space-y-6">
			<div class="flex flex-wrap items-end justify-between gap-4">
				<div>
					<h2 class="font-serif text-2xl text-ink">Pincode Serviceability &amp; Overrides</h2>
					<p class="text-xs text-muted">
						Showing {data.overview.pincodes.length} of {data.overview.total_pincodes} matching pincodes.
					</p>
				</div>

				<form
					method="GET"
					action={resolve('/admin/shipping')}
					class="flex flex-wrap items-center gap-2"
				>
					<input
						name="q"
						type="search"
						value={data.filters.q}
						placeholder="Search pincode or city..."
						aria-label="Search pincodes"
						class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
					/>
					<select
						name="serviceable"
						value={data.filters.serviceable}
						aria-label="Filter serviceability"
						class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
					>
						<option value="">All statuses</option>
						<option value="true">Serviceable</option>
						<option value="false">Blocked</option>
					</select>
					<button
						type="submit"
						class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
					>
						Filter
					</button>
				</form>
			</div>

			{#if data.canWrite}
				<div class="grid gap-6 lg:grid-cols-2">
					<form
						method="POST"
						action="?/upsertPincode"
						{@attach enhance(handleSubmit)}
						class="space-y-4 rounded-md border border-stone bg-linen/50 p-5"
					>
						<h3 class="font-serif text-lg text-ink">Add or Edit Single Pincode</h3>
						<div class="grid gap-3 sm:grid-cols-2">
							<input
								name="pincode"
								type="text"
								maxlength="6"
								required
								placeholder="6-digit pincode"
								aria-label="Pincode"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
							<select
								name="zone_id"
								required
								aria-label="Courier zone"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							>
								{#each data.overview.zones as z (z.id)}
									<option value={z.id}>{z.zone_name} ({z.zone_code})</option>
								{/each}
							</select>
							<input
								name="city"
								type="text"
								placeholder="City (optional)"
								aria-label="City"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
							<input
								name="state"
								type="text"
								placeholder="State (optional)"
								aria-label="State"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
							<select
								name="is_serviceable"
								aria-label="Serviceability"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							>
								<option value="true">Serviceable</option>
								<option value="false">Blocked</option>
							</select>
							<input
								name="blocked_reason"
								type="text"
								placeholder="Blocked reason (if blocked)"
								aria-label="Blocked reason"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
							<input
								name="base_500g_override_inr"
								type="text"
								placeholder="Base 500g override INR (optional)"
								aria-label="Base 500g override INR"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
							<input
								name="extra_500g_override_inr"
								type="text"
								placeholder="Extra 500g override INR (optional)"
								aria-label="Extra 500g override INR"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
							<input
								name="days_min"
								type="number"
								min="1"
								max="30"
								placeholder="Min days override"
								aria-label="Min days override"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
							<input
								name="days_max"
								type="number"
								min="1"
								max="30"
								placeholder="Max days override"
								aria-label="Max days override"
								class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
							/>
						</div>
						<button
							type="submit"
							disabled={saving}
							class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
						>
							Save Pincode Rule
						</button>
					</form>

					<form
						method="POST"
						action="?/bulkImport"
						{@attach enhance(handleSubmit)}
						class="space-y-4 rounded-md border border-stone bg-linen/50 p-5"
					>
						<input type="hidden" name="zone_map_json" value={zoneMapJson} />
						<h3 class="font-serif text-lg text-ink">Bulk Import Pincodes (CSV Lines)</h3>
						<p class="text-xs text-muted">
							Format: <code>pincode,city,state,zone_code[,blocked,reason]</code> (up to 1,000 lines per
							batch).
						</p>
						<select
							name="default_zone_id"
							required
							aria-label="Default zone for bulk import"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm"
						>
							{#each data.overview.zones as z (z.id)}
								<option value={z.id}>Default zone: {z.zone_name} ({z.zone_code})</option>
							{/each}
						</select>
						<textarea
							name="bulk_csv"
							rows="5"
							required
							placeholder={BULK_CSV_PLACEHOLDER}
							class="w-full rounded-sm border border-stone bg-ivory p-3 font-mono text-xs text-ink"
						></textarea>
						<button
							type="submit"
							disabled={saving}
							class="inline-flex min-h-11 items-center rounded-sm border border-ink px-5 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
						>
							Import Pincodes
						</button>
					</form>
				</div>
			{/if}

			<div class="overflow-x-auto rounded-md border border-stone bg-ivory">
				<table class="w-full border-collapse text-left text-sm">
					<thead>
						<tr
							class="border-b border-stone bg-linen/70 text-xs tracking-wider text-muted uppercase"
						>
							<th class="px-4 py-3">Pincode</th>
							<th class="px-4 py-3">Location</th>
							<th class="px-4 py-3">Zone</th>
							<th class="px-4 py-3">Status</th>
							<th class="px-4 py-3">Overrides</th>
						</tr>
					</thead>
					<tbody class="divide-y divide-stone/60">
						{#each data.overview.pincodes as pin (pin.pincode)}
							<tr>
								<td class="px-4 py-3 font-mono font-medium text-ink">{pin.pincode}</td>
								<td class="px-4 py-3 text-muted">
									{pin.city || '—'}{pin.state ? `, ${pin.state}` : ''}
								</td>
								<td class="px-4 py-3 text-ink">{pin.zone_name}</td>
								<td class="px-4 py-3">
									{#if pin.is_serviceable}
										<span class="rounded-sm bg-linen px-2 py-0.5 text-xs text-ink">
											Serviceable
										</span>
									{:else}
										<span
											class="rounded-sm bg-terracotta/15 px-2 py-0.5 text-xs text-terracotta-deep"
										>
											Blocked{pin.blocked_reason ? `: ${pin.blocked_reason}` : ''}
										</span>
									{/if}
								</td>
								<td class="px-4 py-3 text-xs text-muted">
									{#if pin.base_500g_override_paise != null}
										Rate: {formatInrFromPaise(pin.base_500g_override_paise)}
									{:else}
										Zone default
									{/if}
									{#if pin.delivery_days_override_min != null && pin.delivery_days_override_max != null}
										&bull; {pin.delivery_days_override_min}&ndash;{pin.delivery_days_override_max}d
									{/if}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>
		</div>
	{/if}
</section>
