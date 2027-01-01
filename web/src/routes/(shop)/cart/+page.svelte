<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import PincodeChecker from '#lib/components/shop/PincodeChecker.svelte';
	import { formatInrFromPaise, formatPageTitle } from '#lib/utils/format.ts';
	import { readShippingFormState } from '#lib/utils/shipping.ts';
	import { readTaxPreviewFromAction } from '#lib/utils/tax.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let busy = $state(false);

	const handleAction: SubmitFunction = () => {
		busy = true;
		return async ({ update }) => {
			busy = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Shopping Bag')}</title>
	<meta name="robots" content="noindex" />
</svelte:head>

<section class="mx-auto max-w-6xl space-y-8 px-6 py-12 sm:px-8">
	<div
		class="flex flex-col gap-4 border-b border-stone pb-6 sm:flex-row sm:items-end sm:justify-between"
	>
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Your Selection</p>
			<h1 class="font-serif text-3xl tracking-tight text-ink sm:text-4xl">Shopping Bag</h1>
			{#if data.cart && data.cart.item_count > 0}
				<p class="text-sm text-muted">
					{data.cart.item_count}
					{data.cart.item_count === 1 ? 'garment' : 'garments'} &bull; Prices shown inclusive of all taxes
				</p>
			{/if}
		</div>

		{#if data.cart && data.cart.items.length > 0}
			<form method="POST" action="?/clearCart" {@attach enhance(handleAction)}>
				<button
					type="submit"
					disabled={busy}
					class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-muted uppercase hover:border-ink hover:text-ink disabled:opacity-60"
				>
					Clear bag
				</button>
			</form>
		{/if}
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

	{#if !data.cart || data.cart.items.length === 0}
		<div class="space-y-5 rounded-md border border-stone bg-linen/50 p-10 text-center">
			<h2 class="font-serif text-2xl text-ink">Your shopping bag is currently empty</h2>
			<p class="mx-auto max-w-md text-sm text-muted">
				Explore our linen co-ord sets, handcrafted suits, dresses, and bridal silhouettes.
			</p>
			<div>
				<a
					href={resolve('/(shop)')}
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-sm font-medium text-ivory transition-colors duration-200 hover:bg-terracotta-deep"
				>
					Browse Atelier
				</a>
			</div>
		</div>
	{:else}
		{#if data.cart.warnings.length > 0}
			<div class="space-y-1.5 rounded-sm border border-terracotta/35 bg-linen p-4 text-sm text-ink">
				{#each data.cart.warnings as warning (warning)}
					<p>{warning}</p>
				{/each}
			</div>
		{/if}

		<div class="grid gap-10 lg:grid-cols-[1.35fr_0.85fr] lg:items-start">
			<ul class="divide-y divide-stone border-t border-b border-stone">
				{#each data.cart.items as item (item.id)}
					<li class="flex flex-col gap-5 py-6 sm:flex-row">
						<a
							href={resolve('/(shop)/products/[slug]', { slug: item.product_slug })}
							class="relative block aspect-[3/4] w-28 shrink-0 overflow-hidden rounded-sm border border-stone bg-linen sm:w-32"
						>
							{#if item.image}
								<img
									src={item.image.sm_url}
									alt={item.image.alt_text || item.product_title}
									width={item.image.width}
									height={item.image.height}
									class="h-full w-full object-cover"
								/>
							{:else}
								<div
									class="flex h-full items-center justify-center p-2 text-center text-[11px] text-muted"
								>
									Photo pending
								</div>
							{/if}
						</a>

						<div class="flex flex-1 flex-col justify-between gap-4">
							<div class="flex flex-col justify-between gap-3 sm:flex-row">
								<div class="space-y-1.5">
									<p class="text-[11px] tracking-[0.18em] text-terracotta uppercase">
										{item.category_name}
									</p>
									<h2 class="font-serif text-xl text-ink">
										<a
											href={resolve('/(shop)/products/[slug]', { slug: item.product_slug })}
											class="hover:underline"
										>
											{item.product_title}
										</a>
									</h2>
									<div class="flex flex-wrap items-center gap-2 text-xs text-muted">
										<span class="inline-flex items-center gap-1.5">
											<span
												class="inline-block h-3 w-3 rounded-full border border-stone"
												style:background-color={item.color_hex}
											></span>
											<span>{item.color_name}</span>
										</span>
										<span aria-hidden="true">&bull;</span>
										<span class="font-medium text-ink">{item.size_label}</span>
									</div>

									{#if item.is_custom_size && item.measurements}
										<div
											class="mt-2 rounded-sm border border-stone/80 bg-linen/60 p-3 text-xs text-muted"
										>
											<p class="font-medium text-ink">Tailoring Measurements (Inches)</p>
											<p class="mt-1 leading-relaxed">
												Bust {item.measurements.bust_in}&Prime; &bull; Waist {item.measurements
													.waist_in}&Prime; &bull; Hip {item.measurements.hip_in}&Prime; &bull;
												Shoulder {item.measurements.shoulder_in}&Prime; &bull; Sleeve {item
													.measurements.sleeve_length_in}&Prime; &bull; Top {item.measurements
													.top_length_in}&Prime; &bull; Bottom {item.measurements
													.bottom_length_in}&Prime;
											</p>
											{#if item.custom_note}
												<p class="mt-1 italic">Note: {item.custom_note}</p>
											{/if}
											{#if item.custom_lead_time_notice}
												<p class="mt-1 font-medium text-terracotta-deep">
													{item.custom_lead_time_notice}
												</p>
											{/if}
										</div>
									{/if}

									{#if !item.is_available && item.unavailable_reason}
										<p class="text-xs font-medium text-terracotta-deep">
											{item.unavailable_reason}
										</p>
									{/if}
								</div>

								<div class="text-left sm:text-right">
									<p class="text-base font-medium text-ink">
										{formatInrFromPaise(item.line_total_paise)}
									</p>
									<p class="mt-0.5 text-xs text-muted">
										{formatInrFromPaise(item.unit_price_paise)} each
										{#if item.is_above_xl && item.custom_surcharge_paise > 0}
											<span>(incl. +15% above XL)</span>
										{/if}
									</p>
									{#if item.compare_at_price_paise != null}
										<p class="text-xs text-muted line-through">
											{formatInrFromPaise(item.compare_at_price_paise)}
										</p>
									{/if}
								</div>
							</div>

							<div class="flex flex-wrap items-center justify-between gap-4">
								<div class="flex items-center gap-2">
									<form method="POST" action="?/updateQuantity" {@attach enhance(handleAction)}>
										<input type="hidden" name="item_id" value={item.id} />
										<input type="hidden" name="quantity" value={Math.max(1, item.quantity - 1)} />
										<button
											type="submit"
											aria-label={`Decrease quantity for ${item.product_title}`}
											disabled={busy || item.quantity <= 1}
											class="inline-flex min-h-11 min-w-11 items-center justify-center rounded-sm border border-stone bg-ivory text-base text-ink hover:border-ink disabled:opacity-45"
										>
											&minus;
										</button>
									</form>

									<span
										aria-label="Quantity"
										class="inline-flex min-h-11 min-w-8 items-center justify-center text-sm font-medium text-ink"
									>
										{item.quantity}
									</span>

									<form method="POST" action="?/updateQuantity" {@attach enhance(handleAction)}>
										<input type="hidden" name="item_id" value={item.id} />
										<input type="hidden" name="quantity" value={item.quantity + 1} />
										<button
											type="submit"
											aria-label={`Increase quantity for ${item.product_title}`}
											disabled={busy ||
												item.quantity >= 10 ||
												(item.available_qty != null && item.quantity >= item.available_qty)}
											class="inline-flex min-h-11 min-w-11 items-center justify-center rounded-sm border border-stone bg-ivory text-base text-ink hover:border-ink disabled:opacity-45"
										>
											+
										</button>
									</form>
								</div>

								<form method="POST" action="?/removeItem" {@attach enhance(handleAction)}>
									<input type="hidden" name="item_id" value={item.id} />
									<button
										type="submit"
										disabled={busy}
										class="inline-flex min-h-11 items-center text-xs tracking-wider text-muted uppercase underline underline-offset-4 hover:text-terracotta-deep"
									>
										Remove
									</button>
								</form>
							</div>
						</div>
					</li>
				{/each}
			</ul>

			<aside class="space-y-5 rounded-md border border-stone bg-linen/70 p-6">
				<h2 class="font-serif text-2xl text-ink">Bag Summary</h2>

				<dl class="space-y-3 border-b border-stone pb-4 text-sm">
					<div class="flex items-center justify-between">
						<dt class="text-muted">Garments Subtotal</dt>
						<dd class="font-medium text-ink">{formatInrFromPaise(data.cart.subtotal_paise)}</dd>
					</div>
					<div class="flex items-center justify-between gap-2">
						<dt class="text-muted">Taxes</dt>
						{#if (readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview)?.supply_type === 'intra_state'}
							<dd class="text-right text-ink">
								Included GST: CGST
								{formatInrFromPaise(
									(readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview)
										?.total_cgst_paise ?? 0
								)} + SGST
								{formatInrFromPaise(
									(readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview)
										?.total_sgst_paise ?? 0
								)}
							</dd>
						{:else if (readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview)?.supply_type === 'inter_state'}
							<dd class="text-right text-ink">
								Included GST: IGST
								{formatInrFromPaise(
									(readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview)
										?.total_igst_paise ?? 0
								)}
							</dd>
						{:else if readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview}
							<dd class="text-right text-muted">
								Included GST ({formatInrFromPaise(
									(readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview)?.total_gst_paise ??
										0
								)} on
								{formatInrFromPaise(
									(readTaxPreviewFromAction(form).taxPreview ?? data.taxPreview)
										?.total_taxable_paise ?? 0
								)} taxable)
							</dd>
						{:else}
							<dd class="text-muted">Included in price</dd>
						{/if}
					</div>
					{#if readTaxPreviewFromAction(form).taxError ?? data.taxError}
						<p
							role="alert"
							class="rounded-sm border border-terracotta/40 bg-terracotta/10 p-2.5 text-xs text-terracotta-deep"
						>
							{readTaxPreviewFromAction(form).taxError ?? data.taxError}
						</p>
					{/if}
					<div class="flex items-center justify-between">
						<dt class="text-muted">Shipping (India-only prepaid)</dt>
						{#if readShippingFormState(form).quote?.serviceable}
							<dd class="font-medium text-ink">
								{readShippingFormState(form).quote?.shipping_paise === 0
									? 'Free shipping (₹0)'
									: formatInrFromPaise(readShippingFormState(form).quote?.shipping_paise ?? 0)}
							</dd>
						{:else}
							<dd class="text-muted">Calculated at checkout</dd>
						{/if}
					</div>
					{#if readShippingFormState(form).quote?.serviceable}
						<div class="flex items-center justify-between border-t border-stone/60 pt-2.5">
							<dt class="font-medium text-ink">Estimated Total</dt>
							<dd class="font-medium text-ink">
								{formatInrFromPaise(
									data.cart.subtotal_paise +
										(readShippingFormState(form).quote?.shipping_paise ?? 0)
								)}
							</dd>
						</div>
					{/if}
				</dl>

				{#if data.cart.has_custom_items}
					<p class="text-xs leading-relaxed text-muted">
						Custom-sized garments require {data.cart.custom_lead_time_days_min}&ndash;{data.cart
							.custom_lead_time_days_max} extra business days for tailoring.
					</p>
				{/if}

				<PincodeChecker formState={readShippingFormState(form)} />

				{#if data.cart.has_ambiguous_gst_items || data.cart.has_unavailable_items || data.cart.items.some((item) => !item.is_available)}
					<button
						type="button"
						disabled
						class="inline-flex min-h-11 w-full cursor-not-allowed items-center justify-center rounded-sm bg-ink px-6 text-sm font-medium tracking-wider text-ivory uppercase opacity-55"
					>
						Resolve Bag Issues Before Checkout
					</button>
				{:else}
					<a
						href={resolve('/(checkout)/checkout')}
						class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-6 text-sm font-medium tracking-wider text-ivory uppercase transition-colors duration-200 hover:bg-terracotta-deep"
					>
						Proceed to Checkout
					</a>
				{/if}

				<p class="text-xs text-muted">
					Prepaid India-only orders via Razorpay. Final address &amp; GST summary are confirmed on
					the next step.
				</p>
			</aside>
		</div>
	{/if}
</section>
