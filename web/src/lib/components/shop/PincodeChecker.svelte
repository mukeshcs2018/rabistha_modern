<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import type { ApiSchemas } from '#lib/api/client.ts';
	import { formatInrFromPaise } from '#lib/utils/format.ts';
	import { formatWeightKgOrGrams, type ShippingFormState } from '#lib/utils/shipping.ts';

	type ShippingQuote = ApiSchemas['ShippingQuoteResponse'];

	const PINCODE_PATTERN = '[1-9][0-9]{5}';

	interface Props {
		variantId?: string | null;
		quantity?: number;
		isCustomSize?: boolean;
		formState?: ShippingFormState | null;
		quote?: ShippingQuote | null;
		errorMessage?: string | null;
		fieldErrors?: Record<string, string[] | undefined> | null;
		enteredPincode?: string;
	}

	let {
		variantId = null,
		quantity = 1,
		isCustomSize = false,
		formState = null,
		quote = null,
		errorMessage = null,
		fieldErrors = null,
		enteredPincode = ''
	}: Props = $props();

	let activeQuote = $derived(formState ? formState.quote : quote);
	let activeErrorMessage = $derived(formState ? formState.errorMessage : errorMessage);
	let activeFieldErrors = $derived(formState ? formState.fieldErrors : fieldErrors);

	let checking = $state(false);
	let pincodeValue = $state(
		(() =>
			formState?.enteredPincode ||
			formState?.quote?.pincode ||
			enteredPincode ||
			quote?.pincode ||
			'')()
	);

	const handleSubmit: SubmitFunction = () => {
		checking = true;
		return async ({ update }) => {
			checking = false;
			await update({ reset: false });
		};
	};

	function pincodeFieldError(): string | null {
		if (!activeFieldErrors) return null;
		const msgs = activeFieldErrors.pincode;
		return msgs && msgs.length > 0 ? (msgs[0] ?? null) : null;
	}
</script>

<div class="space-y-3 rounded-sm border border-stone bg-linen/55 p-4">
	<div class="flex items-center justify-between gap-2">
		<p class="text-xs font-medium tracking-wider text-ink uppercase">
			Delivery &amp; Shipping Check
		</p>
		<span class="text-[11px] text-muted">India-only prepaid</span>
	</div>

	<form
		method="POST"
		action="?/checkShipping"
		{@attach enhance(handleSubmit)}
		class="flex flex-col gap-2.5 sm:flex-row"
	>
		{#if variantId}
			<input type="hidden" name="variant_id" value={variantId} />
			<input type="hidden" name="quantity" value={quantity} />
			<input type="hidden" name="is_custom_size" value={isCustomSize ? 'true' : 'false'} />
		{/if}

		<div class="flex-1">
			<label for={variantId ? 'product-pincode' : 'cart-pincode'} class="sr-only">
				6-digit delivery pincode
			</label>
			<input
				id={variantId ? 'product-pincode' : 'cart-pincode'}
				name="pincode"
				type="text"
				inputmode="numeric"
				pattern={PINCODE_PATTERN}
				maxlength="6"
				required
				placeholder="Enter 6-digit pincode (e.g., 110001)"
				bind:value={pincodeValue}
				aria-invalid={pincodeFieldError() ? 'true' : undefined}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
			/>
		</div>

		<button
			type="submit"
			disabled={checking}
			class="inline-flex min-h-11 shrink-0 items-center justify-center rounded-sm border border-ink bg-ivory px-5 text-xs font-medium tracking-wider text-ink uppercase transition-colors duration-150 hover:bg-ink hover:text-ivory disabled:opacity-60"
		>
			{checking ? 'Checking...' : 'Check'}
		</button>
	</form>

	{#if pincodeFieldError()}
		<p role="alert" class="text-xs text-terracotta-deep">{pincodeFieldError()}</p>
	{:else if activeErrorMessage}
		<p role="alert" class="text-xs text-terracotta-deep">{activeErrorMessage}</p>
	{/if}

	{#if activeQuote}
		{#if activeQuote.serviceable}
			<div
				role="status"
				class="space-y-1.5 rounded-sm border border-stone bg-ivory p-3 text-xs leading-relaxed text-ink"
			>
				<div class="flex flex-wrap items-center justify-between gap-2">
					<span class="font-medium">
						{activeQuote.city
							? `${activeQuote.city}${activeQuote.state ? `, ${activeQuote.state}` : ''}`
							: activeQuote.pincode}
						{#if activeQuote.zone_name}
							<span class="font-normal text-muted"> &bull; {activeQuote.zone_name}</span>
						{/if}
					</span>
					<span
						class={`font-medium ${activeQuote.shipping_paise === 0 ? 'text-terracotta-deep' : 'text-ink'}`}
					>
						{activeQuote.shipping_paise === 0
							? 'Free shipping (₹0)'
							: formatInrFromPaise(activeQuote.shipping_paise)}
					</span>
				</div>

				{#if activeQuote.delivery_days_min != null && activeQuote.delivery_days_max != null}
					<p class="text-muted">
						Estimated transit: <strong class="text-ink">
							{activeQuote.delivery_days_min}&ndash;{activeQuote.delivery_days_max} business days
						</strong>
						from {activeQuote.origin_pincode}.
						{#if activeQuote.custom_tailoring_days_min != null && activeQuote.custom_tailoring_days_max != null}
							Plus <strong class="text-ink">
								{activeQuote.custom_tailoring_days_min}&ndash;{activeQuote.custom_tailoring_days_max}
								extra business days
							</strong> for custom tailoring.
						{/if}
					</p>
				{/if}

				<p class="text-[11px] text-muted">
					Billable weight: {formatWeightKgOrGrams(activeQuote.billable_weight_grams)}
					{#if activeQuote.volumetric_weight_grams > activeQuote.actual_weight_grams}
						(volumetric {formatWeightKgOrGrams(activeQuote.volumetric_weight_grams)} vs actual {formatWeightKgOrGrams(
							activeQuote.actual_weight_grams
						)})
					{/if}
					{#if activeQuote.free_shipping_remaining_paise != null}
						&bull; Add {formatInrFromPaise(activeQuote.free_shipping_remaining_paise)} more for free shipping.
					{/if}
				</p>
			</div>
		{:else}
			<div
				role="alert"
				class="rounded-sm border border-terracotta/40 bg-terracotta/10 p-3 text-xs text-terracotta-deep"
			>
				{activeQuote.message}
			</div>
		{/if}
	{/if}
</div>
