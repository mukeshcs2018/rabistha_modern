<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import {
		formatCustomWorkTaxModeLabel,
		formatGstRatePercent,
		formatShippingTaxModeLabel,
		toIstDateInputValue
	} from '#lib/utils/tax.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let saving = $state(false);

	const GSTIN_PLACEHOLDER = 'Optional until confirmed (e.g. 08AABCU9603R1ZM)';

	function paiseToRupeesInput(paise: number): string {
		const rupees = paise / 100;
		return Number.isInteger(rupees) ? String(rupees) : rupees.toFixed(2);
	}

	function bpsToPercentInput(bps: number): string {
		const pct = bps / 100;
		return Number.isInteger(pct) ? String(pct) : pct.toFixed(2).replace(/\.?0+$/, '');
	}

	const handleSubmit: SubmitFunction = () => {
		saving = true;
		return async ({ update }) => {
			saving = false;
			await update({ reset: false });
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('GST & Tax — Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-6xl space-y-10 px-6 py-12 sm:px-8">
	<div class="space-y-2 border-b border-stone pb-6">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">GST &amp; Legal Compliance</p>
		<h1 class="font-serif text-3xl tracking-tight text-ink">
			GST Tax Profile &amp; Effective Rules
		</h1>
		<p class="text-sm text-muted">
			Manage your seller legal name, GSTIN, place-of-supply state, CA treatment for custom sizing
			and shipping, and effective-dated GST slab rules.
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
				<h2 class="font-serif text-2xl text-ink">Seller Legal &amp; GST Settings</h2>
				<span class="text-xs text-muted">
					Updated {formatKolkataDateTime(data.overview.settings.updated_at)}
				</span>
			</div>

			<div class="grid gap-4 sm:grid-cols-2 lg:grid-cols-3">
				<div class="space-y-1.5">
					<label for="tax-legal-name" class="block text-xs tracking-wider text-muted uppercase">
						Legal entity name
					</label>
					<input
						id="tax-legal-name"
						name="legal_name"
						type="text"
						maxlength="160"
						required
						disabled={!data.canWrite}
						value={data.overview.settings.legal_name}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="tax-gstin" class="block text-xs tracking-wider text-muted uppercase">
						GSTIN
					</label>
					<input
						id="tax-gstin"
						name="gstin"
						type="text"
						maxlength="15"
						placeholder={GSTIN_PLACEHOLDER}
						disabled={!data.canWrite}
						value={data.overview.settings.gstin ?? ''}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 font-mono text-sm text-ink uppercase"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="tax-state" class="block text-xs tracking-wider text-muted uppercase">
						Seller state (place of origin)
					</label>
					<select
						id="tax-state"
						name="seller_state_code"
						disabled={!data.canWrite}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					>
						{#each data.overview.indian_states as st (st.code)}
							<option
								value={st.code}
								selected={st.code === data.overview.settings.seller_state_code}
							>
								{st.code} — {st.name}
							</option>
						{/each}
					</select>
				</div>

				<div class="space-y-1.5 sm:col-span-2">
					<label for="tax-address" class="block text-xs tracking-wider text-muted uppercase">
						Registered business address
					</label>
					<input
						id="tax-address"
						name="registered_address"
						type="text"
						maxlength="300"
						required
						disabled={!data.canWrite}
						value={data.overview.settings.registered_address}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="grid grid-cols-2 gap-3">
					<div class="space-y-1.5">
						<label for="tax-hsn" class="block text-xs tracking-wider text-muted uppercase">
							Default HSN
						</label>
						<input
							id="tax-hsn"
							name="default_hsn_code"
							type="text"
							maxlength="8"
							required
							disabled={!data.canWrite}
							value={data.overview.settings.default_hsn_code}
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 font-mono text-sm text-ink"
						/>
					</div>
					<div class="space-y-1.5">
						<label for="tax-prefix" class="block text-xs tracking-wider text-muted uppercase">
							Invoice prefix
						</label>
						<input
							id="tax-prefix"
							name="invoice_prefix"
							type="text"
							maxlength="6"
							required
							disabled={!data.canWrite}
							value={data.overview.settings.invoice_prefix}
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 font-mono text-sm text-ink uppercase"
						/>
					</div>
				</div>

				<div class="space-y-1.5">
					<label for="tax-shipping-mode" class="block text-xs tracking-wider text-muted uppercase">
						Shipping GST treatment
					</label>
					<select
						id="tax-shipping-mode"
						name="shipping_tax_mode"
						disabled={!data.canWrite}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					>
						<option value="exempt" selected={data.overview.settings.shipping_tax_mode === 'exempt'}>
							{formatShippingTaxModeLabel('exempt')}
						</option>
						<option value="flat_5" selected={data.overview.settings.shipping_tax_mode === 'flat_5'}>
							{formatShippingTaxModeLabel('flat_5')}
						</option>
						<option
							value="flat_18"
							selected={data.overview.settings.shipping_tax_mode === 'flat_18'}
						>
							{formatShippingTaxModeLabel('flat_18')}
						</option>
						<option
							value="match_highest_garment"
							selected={data.overview.settings.shipping_tax_mode === 'match_highest_garment'}
						>
							{formatShippingTaxModeLabel('match_highest_garment')}
						</option>
					</select>
				</div>

				<div class="space-y-1.5 sm:col-span-2">
					<label for="tax-custom-mode" class="block text-xs tracking-wider text-muted uppercase">
						Custom-size (+15%) tailoring surcharge GST treatment
					</label>
					<select
						id="tax-custom-mode"
						name="custom_work_tax_mode"
						disabled={!data.canWrite}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					>
						<option
							value="included_in_garment"
							selected={data.overview.settings.custom_work_tax_mode === 'included_in_garment'}
						>
							{formatCustomWorkTaxModeLabel('included_in_garment')}
						</option>
						<option
							value="separate_18"
							selected={data.overview.settings.custom_work_tax_mode === 'separate_18'}
						>
							{formatCustomWorkTaxModeLabel('separate_18')}
						</option>
					</select>
				</div>
			</div>

			{#if data.canWrite}
				<div class="flex justify-end">
					<button
						type="submit"
						disabled={saving}
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep disabled:opacity-60"
					>
						Save Legal &amp; GST Settings
					</button>
				</div>
			{/if}
		</form>

		<div class="space-y-5">
			<div class="space-y-1">
				<h2 class="font-serif text-2xl text-ink">Effective-Dated GST Rules</h2>
				<p class="text-xs text-muted">
					Garments up to the taxable threshold use the lower GST slab; prices strictly in the gap
					between tax-inclusive thresholds are blocked pending CA clarification.
				</p>
			</div>

			<div class="space-y-4">
				{#each data.overview.rules as rule (rule.id)}
					<form
						method="POST"
						action="?/updateRule"
						{@attach enhance(handleSubmit)}
						class="space-y-4 rounded-md border border-stone bg-ivory p-5"
					>
						<input type="hidden" name="rule_id" value={rule.id} />

						<div class="flex flex-wrap items-center justify-between gap-2">
							<div>
								<h3 class="font-serif text-lg text-ink">
									{rule.title}
								</h3>
								<p class="text-xs text-muted">
									Code: <span class="font-mono text-ink">{rule.rule_code}</span> &bull; HSN
									<span class="font-mono text-ink">{rule.hsn_code}</span> &bull; Rates:
									<span class="font-medium text-ink">
										{formatGstRatePercent(rule.lower_rate_bps)} /
										{formatGstRatePercent(rule.upper_rate_bps)}
									</span>
									{#if rule.ambiguous_inclusive_min_paise != null && rule.ambiguous_inclusive_max_paise != null}
										&bull; Blocked ambiguous inclusive band:
										<span class="font-medium text-terracotta-deep">
											{formatInrFromPaise(
												rule.ambiguous_inclusive_min_paise
											)}&ndash;{formatInrFromPaise(rule.ambiguous_inclusive_max_paise)}
										</span>
									{/if}
								</p>
							</div>
							<span
								class={`rounded-sm px-2.5 py-1 text-xs font-medium ${rule.is_active ? 'bg-linen text-ink' : 'bg-stone/40 text-muted'}`}
							>
								{rule.is_active ? 'Active' : 'Inactive'}
							</span>
						</div>

						<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-6">
							<div class="space-y-1 lg:col-span-2">
								<label for={`title-${rule.id}`} class="block text-xs text-muted">Rule title</label>
								<input
									id={`title-${rule.id}`}
									name="title"
									type="text"
									maxlength="120"
									required
									disabled={!data.canWrite}
									value={rule.title}
									class="min-h-11 w-full rounded-sm border border-stone bg-linen/30 px-3 text-sm"
								/>
							</div>

							<div class="space-y-1">
								<label for={`hsn-${rule.id}`} class="block text-xs text-muted">HSN</label>
								<input
									id={`hsn-${rule.id}`}
									name="hsn_code"
									type="text"
									maxlength="8"
									required
									disabled={!data.canWrite}
									value={rule.hsn_code}
									class="min-h-11 w-full rounded-sm border border-stone bg-linen/30 px-3 font-mono text-sm"
								/>
							</div>

							<div class="space-y-1">
								<label for={`thresh-${rule.id}`} class="block text-xs text-muted">
									Threshold (INR)
								</label>
								<input
									id={`thresh-${rule.id}`}
									name="threshold_inr"
									type="text"
									required
									disabled={!data.canWrite}
									value={paiseToRupeesInput(rule.threshold_taxable_paise)}
									class="min-h-11 w-full rounded-sm border border-stone bg-linen/30 px-3 text-sm"
								/>
							</div>

							<div class="space-y-1">
								<label for={`low-${rule.id}`} class="block text-xs text-muted">Lower (%)</label>
								<input
									id={`low-${rule.id}`}
									name="lower_rate_pct"
									type="text"
									required
									disabled={!data.canWrite}
									value={bpsToPercentInput(rule.lower_rate_bps)}
									class="min-h-11 w-full rounded-sm border border-stone bg-linen/30 px-3 text-sm"
								/>
							</div>

							<div class="space-y-1">
								<label for={`high-${rule.id}`} class="block text-xs text-muted">Upper (%)</label>
								<input
									id={`high-${rule.id}`}
									name="upper_rate_pct"
									type="text"
									required
									disabled={!data.canWrite}
									value={bpsToPercentInput(rule.upper_rate_bps)}
									class="min-h-11 w-full rounded-sm border border-stone bg-linen/30 px-3 text-sm"
								/>
							</div>

							<div class="space-y-1">
								<label for={`from-${rule.id}`} class="block text-xs text-muted">
									Effective from (IST)
								</label>
								<input
									id={`from-${rule.id}`}
									name="effective_from_date"
									type="date"
									required
									disabled={!data.canWrite}
									value={toIstDateInputValue(rule.effective_from)}
									class="min-h-11 w-full rounded-sm border border-stone bg-linen/30 px-3 text-sm"
								/>
							</div>

							<div class="space-y-1">
								<label for={`to-${rule.id}`} class="block text-xs text-muted">
									Effective to (optional)
								</label>
								<input
									id={`to-${rule.id}`}
									name="effective_to_date"
									type="date"
									disabled={!data.canWrite}
									value={toIstDateInputValue(rule.effective_to)}
									class="min-h-11 w-full rounded-sm border border-stone bg-linen/30 px-3 text-sm"
								/>
							</div>

							<div class="flex items-end">
								<label class="inline-flex min-h-11 items-center gap-2 text-sm text-ink">
									<input
										type="checkbox"
										name="is_active"
										checked={rule.is_active}
										disabled={!data.canWrite}
										class="h-4 w-4 rounded-sm border-stone"
									/>
									<span>Active</span>
								</label>
							</div>
						</div>

						{#if data.canWrite}
							<div class="flex justify-end">
								<button
									type="submit"
									disabled={saving}
									class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory disabled:opacity-60"
								>
									Update Rule
								</button>
							</div>
						{/if}
					</form>
				{/each}
			</div>

			{#if data.canWrite}
				<form
					method="POST"
					action="?/createRule"
					{@attach enhance(handleSubmit)}
					class="space-y-4 rounded-md border border-stone bg-linen/50 p-5"
				>
					<h3 class="font-serif text-lg text-ink">Schedule New Effective-Dated GST Rule</h3>
					<div class="grid gap-3 sm:grid-cols-2 lg:grid-cols-4">
						<input
							name="rule_code"
							type="text"
							required
							placeholder="Rule code (e.g. garment_fy27)"
							aria-label="Rule code"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 font-mono text-sm"
						/>
						<input
							name="title"
							type="text"
							required
							placeholder="Rule description"
							aria-label="Rule description"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="hsn_code"
							type="text"
							required
							value="6204"
							aria-label="HSN code"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 font-mono text-sm"
						/>
						<input
							name="threshold_inr"
							type="text"
							required
							value="2500"
							placeholder="Taxable threshold INR"
							aria-label="Threshold INR"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="lower_rate_pct"
							type="text"
							required
							value="5"
							placeholder="Lower %"
							aria-label="Lower GST percentage"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="upper_rate_pct"
							type="text"
							required
							value="18"
							placeholder="Upper %"
							aria-label="Upper GST percentage"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="effective_from_date"
							type="date"
							required
							aria-label="Effective from date IST"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
						<input
							name="effective_to_date"
							type="date"
							aria-label="Effective to date IST optional"
							class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
						/>
					</div>

					<div class="flex flex-wrap items-center justify-between gap-3">
						<label class="inline-flex min-h-11 items-center gap-2 text-sm text-ink">
							<input
								type="checkbox"
								name="is_active"
								checked
								class="h-4 w-4 rounded-sm border-stone"
							/>
							<span>Activate immediately within effective date window</span>
						</label>
						<button
							type="submit"
							disabled={saving}
							class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
						>
							Create GST Rule
						</button>
					</div>
				</form>
			{/if}
		</div>
	{/if}
</section>
