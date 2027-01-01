<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let submitting = $state(false);

	let canWriteCatalog = $derived(data.user.permissions.includes('catalog:write'));
	let readyMediaCount = $derived(
		data.product.media.filter((item) => item.status === 'ready').length
	);
	let uniqueColors = $derived(
		Array.from(new Set(data.product.variants.map((v) => v.color_name))).sort((a, b) =>
			a.localeCompare(b)
		)
	);

	function buildSwappedOrderIds(index: number, delta: -1 | 1): string {
		const ids = data.product.media.map((m) => m.id);
		const swapWith = index + delta;
		if (swapWith < 0 || swapWith >= ids.length) return ids.join(',');
		const current = ids[index];
		const neighbor = ids[swapWith];
		if (!current || !neighbor) return ids.join(',');
		ids[index] = neighbor;
		ids[swapWith] = current;
		return ids.join(',');
	}

	function formatPaiseAsInrInput(paise: number): string {
		const whole = Math.trunc(paise / 100);
		const rem = Math.abs(paise % 100);
		return rem === 0 ? String(whole) : `${whole}.${String(rem).padStart(2, '0')}`;
	}

	const handleSubmit: SubmitFunction = () => {
		submitting = true;
		return async ({ update }) => {
			submitting = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle(`${data.product.title} — Catalog Admin`)}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-10 px-6 py-12 sm:px-8">
	<div class="flex flex-col gap-4 sm:flex-row sm:items-start sm:justify-between">
		<div class="space-y-2">
			<a
				href={resolve('/admin/catalog')}
				class="inline-flex min-h-11 items-center text-xs tracking-wider text-muted uppercase hover:text-ink"
			>
				&larr; Back to catalog
			</a>
			<div class="flex flex-wrap items-center gap-3">
				<h1 class="font-serif text-3xl tracking-tight text-ink">{data.product.title}</h1>
				<span
					class={`rounded-sm px-2.5 py-0.5 text-xs tracking-wider uppercase ${
						data.product.status === 'published'
							? 'bg-ink text-ivory'
							: data.product.status === 'archived'
								? 'border border-stone text-muted'
								: 'bg-linen text-ink'
					}`}
				>
					{data.product.status}
				</span>
			</div>
			<p class="text-xs text-muted">
				<code>/products/{data.product.slug}</code> &bull; Updated
				{formatKolkataDateTime(data.product.updated_at)}
				{#if data.product.status === 'published'}
					&bull;
					<a
						href={resolve('/(shop)/products/[slug]', { slug: data.product.slug })}
						class="underline underline-offset-2 hover:text-ink"
					>
						View live product page
					</a>
				{/if}
			</p>
		</div>

		{#if canWriteCatalog}
			<div class="flex flex-wrap gap-2">
				{#if data.product.status !== 'published'}
					<form method="POST" action="?/setStatus" {@attach enhance(handleSubmit)}>
						<input type="hidden" name="status" value="published" />
						<button
							type="submit"
							disabled={submitting}
							class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep disabled:opacity-50"
						>
							Publish product
						</button>
					</form>
				{/if}
				{#if data.product.status === 'published'}
					<form method="POST" action="?/setStatus" {@attach enhance(handleSubmit)}>
						<input type="hidden" name="status" value="draft" />
						<button
							type="submit"
							disabled={submitting}
							class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium text-ink hover:bg-linen"
						>
							Unpublish to draft
						</button>
					</form>
				{/if}
				{#if data.product.status !== 'archived'}
					<form method="POST" action="?/setStatus" {@attach enhance(handleSubmit)}>
						<input type="hidden" name="status" value="archived" />
						<button
							type="submit"
							disabled={submitting}
							class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs text-muted hover:border-ink hover:text-ink"
						>
							Archive
						</button>
					</form>
				{/if}
			</div>
		{/if}
	</div>

	{#if form && 'message' in form && form.message}
		<div
			role="alert"
			class="space-y-1 rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			<p>{form.message}</p>
			{#if 'fields' in form && form.fields}
				<ul class="list-disc pl-5 text-xs">
					{#each Object.entries(form.fields) as [field, msgs] (field)}
						<li><strong>{field}:</strong> {msgs.join(', ')}</li>
					{/each}
				</ul>
			{/if}
		</div>
	{/if}

	{#if form && 'successMessage' in form && form.successMessage}
		<div role="status" class="rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink">
			{form.successMessage}
		</div>
	{/if}

	<div
		class={`rounded-md border p-5 text-sm ${
			data.product.compliance.publishable
				? 'border-stone bg-linen/50 text-ink'
				: 'border-terracotta/40 bg-terracotta/5 text-terracotta-deep'
		}`}
	>
		{#if data.product.compliance.publishable}
			<strong>Publish check passed:</strong> All Legal Metrology disclosures and active variant rules
			are satisfied.
		{:else}
			<strong>Blocked from publishing:</strong> Complete the following required items before setting
			status to <code>published</code>:
			<span class="font-medium">{data.product.compliance.missing_fields.join(', ')}</span>.
		{/if}
	</div>

	<form
		method="POST"
		action="?/saveProduct"
		{@attach enhance(handleSubmit)}
		class="space-y-8 rounded-md border border-stone bg-ivory p-6"
	>
		<div class="space-y-5">
			<h2 class="font-serif text-xl text-ink">Core Copy &amp; Categorisation</h2>
			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<label for="edit-cat" class="block text-xs tracking-wider text-muted uppercase">
						Collection
					</label>
					<select
						id="edit-cat"
						name="category_id"
						value={data.product.category.id}
						disabled={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					>
						{#each data.categories as cat (cat.id)}
							<option value={cat.id}>{cat.name}</option>
						{/each}
					</select>
				</div>

				<div class="space-y-1.5">
					<label for="edit-slug" class="block text-xs tracking-wider text-muted uppercase">
						URL Slug (301 redirect recorded if already published)
					</label>
					<input
						id="edit-slug"
						name="slug"
						type="text"
						required
						value={data.product.slug}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="edit-title" class="block text-xs tracking-wider text-muted uppercase">
						Title
					</label>
					<input
						id="edit-title"
						name="title"
						type="text"
						required
						value={data.product.title}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="edit-subtitle" class="block text-xs tracking-wider text-muted uppercase">
						Subtitle
					</label>
					<input
						id="edit-subtitle"
						name="subtitle"
						type="text"
						value={data.product.subtitle}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="edit-fabric" class="block text-xs tracking-wider text-muted uppercase">
						Fabric
					</label>
					<input
						id="edit-fabric"
						name="fabric"
						type="text"
						value={data.product.fabric}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="edit-embroidery" class="block text-xs tracking-wider text-muted uppercase">
						Embroidery
					</label>
					<input
						id="edit-embroidery"
						name="embroidery"
						type="text"
						value={data.product.embroidery}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5 sm:col-span-2">
					<label for="edit-desc" class="block text-xs tracking-wider text-muted uppercase">
						Editorial Description
					</label>
					<textarea
						id="edit-desc"
						name="description"
						rows="3"
						readonly={!canWriteCatalog}
						class="w-full rounded-sm border border-stone bg-ivory p-3 text-sm text-ink focus:border-ink focus:outline-none"
						>{data.product.description}</textarea
					>
				</div>

				<div class="flex flex-wrap gap-6 sm:col-span-2">
					<label class="inline-flex min-h-11 items-center gap-2 text-sm text-ink">
						<input
							type="checkbox"
							name="allow_custom_size"
							checked={data.product.allow_custom_size}
							disabled={!canWriteCatalog}
							class="h-4 w-4 accent-terracotta-deep"
						/>
						Allow custom size option
					</label>

					<label class="inline-flex min-h-11 items-center gap-2 text-sm text-ink">
						<input
							type="checkbox"
							name="is_featured"
							checked={data.product.is_featured}
							disabled={!canWriteCatalog}
							class="h-4 w-4 accent-terracotta-deep"
						/>
						Featured on Atelier Home
					</label>
				</div>
			</div>
		</div>

		<div class="space-y-5 border-t border-stone pt-6">
			<div>
				<h2 class="font-serif text-xl text-ink">
					Legal Metrology &amp; Consumer Protection Disclosures
				</h2>
				<p class="mt-1 text-xs text-muted">
					All mandatory fields below must be filled before publishing.
				</p>
			</div>

			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<label for="lm-generic" class="block text-xs tracking-wider text-muted uppercase">
						Generic Name *
					</label>
					<input
						id="lm-generic"
						name="generic_name"
						type="text"
						value={data.product.generic_name}
						placeholder="Women Co-ord Set"
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="lm-qty" class="block text-xs tracking-wider text-muted uppercase">
						Net Quantity (pieces) *
					</label>
					<input
						id="lm-qty"
						name="net_quantity"
						type="number"
						min="1"
						value={data.product.net_quantity}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="lm-material" class="block text-xs tracking-wider text-muted uppercase">
						Material Composition *
					</label>
					<input
						id="lm-material"
						name="material"
						type="text"
						value={data.product.material}
						placeholder="100% European Linen"
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="lm-care" class="block text-xs tracking-wider text-muted uppercase">
						Care Instructions *
					</label>
					<input
						id="lm-care"
						name="care_instructions"
						type="text"
						value={data.product.care_instructions}
						placeholder="Dry clean or gentle cold hand wash"
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="lm-origin" class="block text-xs tracking-wider text-muted uppercase">
						Country of Origin *
					</label>
					<input
						id="lm-origin"
						name="country_of_origin"
						type="text"
						value={data.product.country_of_origin}
						placeholder="India"
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="lm-mfg-date" class="block text-xs tracking-wider text-muted uppercase">
						Month &amp; Year of Manufacture *
					</label>
					<input
						id="lm-mfg-date"
						name="manufacture_month_year"
						type="text"
						value={data.product.manufacture_month_year}
						placeholder="January 2027"
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5 sm:col-span-2">
					<label for="lm-mfg" class="block text-xs tracking-wider text-muted uppercase">
						Manufactured &amp; Packed By (Name + Postal Address) *
					</label>
					<input
						id="lm-mfg"
						name="manufacturer_details"
						type="text"
						value={data.product.manufacturer_details}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="lm-contact" class="block text-xs tracking-wider text-muted uppercase">
						Consumer Care Contact *
					</label>
					<input
						id="lm-contact"
						name="consumer_care_contact"
						type="text"
						value={data.product.consumer_care_contact}
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="lm-hsn" class="block text-xs tracking-wider text-muted uppercase">
						HSN Code (4–8 digits, optional)
					</label>
					<input
						id="lm-hsn"
						name="hsn_code"
						type="text"
						value={data.product.hsn_code}
						placeholder="6204"
						readonly={!canWriteCatalog}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>
			</div>
		</div>

		{#if canWriteCatalog}
			<div class="flex justify-end border-t border-stone pt-4">
				<button
					type="submit"
					disabled={submitting}
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-sm font-medium text-ivory hover:bg-terracotta-deep disabled:opacity-50"
				>
					Save product details
				</button>
			</div>
		{/if}
	</form>

	<section class="space-y-6">
		<div class="space-y-1">
			<h2 class="font-serif text-2xl text-ink">Colour &amp; Size Variants</h2>
			<p class="text-xs text-muted">
				GST policy rejects inclusive selling prices strictly between ₹2,625.01 and ₹2,950.00. Price
				cuts automatically compare against the lowest price recorded in the preceding 30 days.
			</p>
		</div>

		{#if form && 'variantHistory' in form && form.variantHistory}
			<div class="rounded-md border border-stone bg-linen/50 p-4 text-xs">
				<p class="font-medium text-ink">
					Price history recorded for <code>{form.variantHistory.sku}</code>
				</p>
				<ul class="mt-2 space-y-1 text-muted">
					{#each form.variantHistory.points as point (point.id)}
						<li>
							{formatInrFromPaise(point.price_paise)} on {formatKolkataDateTime(point.recorded_at)}
						</li>
					{/each}
				</ul>
			</div>
		{/if}

		{#if data.product.variants.length === 0}
			<p class="rounded-md border border-stone bg-linen/40 p-6 text-sm text-muted">
				No variants added yet.
			</p>
		{:else}
			<div class="space-y-3">
				{#each data.product.variants as variant (variant.id)}
					<div class="rounded-md border border-stone bg-ivory p-5">
						<div class="mb-4 flex flex-wrap items-center justify-between gap-2">
							<div class="flex flex-wrap items-center gap-2.5">
								<span
									class="inline-block h-4 w-4 rounded-full border border-stone"
									style:background-color={variant.color_hex}
								></span>
								<span class="font-medium text-ink">
									{variant.color_name} &bull; {variant.size_code}
								</span>
								<code class="text-xs text-muted">{variant.sku}</code>
								{#if variant.compare_at_price_paise != null && variant.compare_at_price_paise > variant.price_paise}
									<span class="rounded-sm bg-linen px-2 py-0.5 text-[11px] text-ink">
										30d prior low: {formatInrFromPaise(variant.compare_at_price_paise)}
									</span>
								{/if}
							</div>
							<span class="text-xs text-muted">
								Available: {variant.available_qty} (Reserved: {variant.reserved_qty})
							</span>
						</div>

						{#if canWriteCatalog}
							<form
								method="POST"
								action="?/updateVariant"
								{@attach enhance(handleSubmit)}
								class="grid gap-3 sm:grid-cols-5"
							>
								<input type="hidden" name="variant_id" value={variant.id} />

								<div class="space-y-1">
									<label
										for={`price-${variant.id}`}
										class="block text-[11px] tracking-wider text-muted uppercase"
									>
										Selling ₹
									</label>
									<input
										id={`price-${variant.id}`}
										name="price_inr"
										type="text"
										required
										value={formatPaiseAsInrInput(variant.price_paise)}
										class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
									/>
								</div>

								<div class="space-y-1">
									<label
										for={`mrp-${variant.id}`}
										class="block text-[11px] tracking-wider text-muted uppercase"
									>
										MRP ₹
									</label>
									<input
										id={`mrp-${variant.id}`}
										name="mrp_inr"
										type="text"
										required
										value={formatPaiseAsInrInput(variant.mrp_paise)}
										class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
									/>
								</div>

								<div class="space-y-1">
									<label
										for={`stock-${variant.id}`}
										class="block text-[11px] tracking-wider text-muted uppercase"
									>
										Stock Qty
									</label>
									<input
										id={`stock-${variant.id}`}
										name="stock_qty"
										type="number"
										min="0"
										required
										value={variant.stock_qty}
										class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
									/>
								</div>

								<div class="flex items-end">
									<label class="inline-flex min-h-11 items-center gap-2 text-xs text-ink">
										<input
											type="checkbox"
											name="is_active"
											checked={variant.is_active}
											class="h-4 w-4 accent-terracotta-deep"
										/>
										Active
									</label>
								</div>

								<div class="flex items-end justify-end">
									<button
										type="submit"
										disabled={submitting}
										class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium text-ink hover:bg-ink hover:text-ivory"
									>
										Update
									</button>
								</div>
							</form>
						{/if}
					</div>
				{/each}
			</div>
		{/if}

		{#if canWriteCatalog}
			<form
				method="POST"
				action="?/addVariant"
				{@attach enhance(handleSubmit)}
				class="grid gap-4 rounded-md border border-stone bg-linen/50 p-6 sm:grid-cols-3"
			>
				<h3 class="font-serif text-lg text-ink sm:col-span-3">Add Variant</h3>

				<div class="space-y-1.5">
					<label for="var-sku" class="block text-xs tracking-wider text-muted uppercase">
						SKU *
					</label>
					<input
						id="var-sku"
						name="sku"
						type="text"
						required
						placeholder="RBS-CRD-IVR-M"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="var-color" class="block text-xs tracking-wider text-muted uppercase">
						Colour Name *
					</label>
					<input
						id="var-color"
						name="color_name"
						type="text"
						required
						placeholder="Ivory"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="var-hex" class="block text-xs tracking-wider text-muted uppercase">
						Colour Hex *
					</label>
					<input
						id="var-hex"
						name="color_hex"
						type="text"
						required
						value="#FAF8F5"
						pattern="^#[0-9A-Fa-f]{'{6}'}$"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="var-size" class="block text-xs tracking-wider text-muted uppercase">
						Size *
					</label>
					<select
						id="var-size"
						name="size_code"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					>
						<option value="XS">XS</option>
						<option value="S">S</option>
						<option value="M" selected>M</option>
						<option value="L">L</option>
						<option value="XL">XL</option>
						<option value="XXL">XXL</option>
						<option value="FREE">FREE</option>
					</select>
				</div>

				<div class="space-y-1.5">
					<label for="var-price" class="block text-xs tracking-wider text-muted uppercase">
						Selling Price (₹) *
					</label>
					<input
						id="var-price"
						name="price_inr"
						type="text"
						required
						placeholder="3800"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="var-mrp" class="block text-xs tracking-wider text-muted uppercase">
						MRP (₹) *
					</label>
					<input
						id="var-mrp"
						name="mrp_inr"
						type="text"
						required
						placeholder="4200"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="var-stock" class="block text-xs tracking-wider text-muted uppercase">
						Stock Qty *
					</label>
					<input
						id="var-stock"
						name="stock_qty"
						type="number"
						min="0"
						required
						value="10"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="var-weight" class="block text-xs tracking-wider text-muted uppercase">
						Weight (grams)
					</label>
					<input
						id="var-weight"
						name="weight_grams"
						type="number"
						min="1"
						value="450"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="flex items-end justify-end">
					<button
						type="submit"
						disabled={submitting}
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep disabled:opacity-50"
					>
						Add variant
					</button>
				</div>
			</form>
		{/if}
	</section>

	<section class="space-y-6 border-t border-stone pt-8">
		<div class="flex flex-wrap items-center justify-between gap-3">
			<div class="space-y-1">
				<h2 class="font-serif text-2xl text-ink">Garment Photos &amp; Colour Galleries</h2>
				<p class="text-xs text-muted">
					Upload JPEG, PNG, or WebP photos (max 15 MB). Background jobs strip metadata and encode
					400w / 800w / 1400w WebPs plus Open Graph previews.
				</p>
			</div>

			<a
				href={resolve('/admin/catalog/[id]', { id: data.product.id })}
				data-sveltekit-reload
				class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs text-ink hover:border-ink"
			>
				Refresh media status
			</a>
		</div>

		{#if readyMediaCount === 0}
			<p class="rounded-md border border-stone bg-linen/60 p-4 text-xs text-muted">
				This product currently has 0 ready photos. Storefront cards will display a calm linen
				placeholder until at least one photo finishes processing.
			</p>
		{/if}

		{#if canWriteCatalog}
			<form
				method="POST"
				action="?/uploadMedia"
				enctype="multipart/form-data"
				{@attach enhance(handleSubmit)}
				class="grid gap-4 rounded-md border border-stone bg-linen/50 p-6 sm:grid-cols-2"
			>
				<h3 class="font-serif text-lg text-ink sm:col-span-2">Upload Photo</h3>

				<div class="space-y-1.5">
					<label for="media-file" class="block text-xs tracking-wider text-muted uppercase">
						Image File (JPEG, PNG, WebP) *
					</label>
					<input
						id="media-file"
						name="file"
						type="file"
						required
						accept="image/jpeg,image/png,image/webp,.jpg,.jpeg,.png,.webp"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 py-2 text-sm text-ink file:mr-3 file:rounded-sm file:border-0 file:bg-linen file:px-3 file:py-1 file:text-xs file:font-medium file:text-ink"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="media-color" class="block text-xs tracking-wider text-muted uppercase">
						Colourway Scope
					</label>
					<select
						id="media-color"
						name="color_name"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					>
						<option value="">All colours (shared gallery)</option>
						{#each uniqueColors as cName (cName)}
							<option value={cName}>{cName}</option>
						{/each}
					</select>
				</div>

				<div class="space-y-1.5">
					<label for="media-alt" class="block text-xs tracking-wider text-muted uppercase">
						Descriptive Alt Text (Accessibility)
					</label>
					<input
						id="media-alt"
						name="alt_text"
						type="text"
						maxlength="220"
						placeholder="Front view of ivory linen co-ord set with tonal embroidery"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
					/>
				</div>

				<div class="flex flex-wrap items-end justify-between gap-4">
					<div class="flex items-center gap-4">
						<div class="w-24 space-y-1.5">
							<label for="media-sort" class="block text-xs tracking-wider text-muted uppercase">
								Order
							</label>
							<input
								id="media-sort"
								name="sort_order"
								type="number"
								value={data.product.media.length}
								class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink"
							/>
						</div>

						<label class="inline-flex min-h-11 items-center gap-2 pt-4 text-xs text-ink">
							<input
								type="checkbox"
								name="is_primary"
								checked={data.product.media.length === 0}
								class="h-4 w-4 accent-terracotta-deep"
							/>
							Primary image
						</label>
					</div>

					<button
						type="submit"
						disabled={submitting}
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep disabled:opacity-50"
					>
						Upload &amp; process
					</button>
				</div>
			</form>
		{/if}

		{#if data.product.media.length > 0}
			<ul class="space-y-4">
				{#each data.product.media as item, idx (item.id)}
					<li class="rounded-md border border-stone bg-ivory p-5">
						<div class="flex flex-col gap-5 sm:flex-row">
							<div
								class="h-32 w-24 shrink-0 overflow-hidden rounded-sm border border-stone bg-linen"
							>
								{#if item.sm_url && item.width && item.height}
									<img
										src={item.sm_url}
										width={item.width}
										height={item.height}
										alt={item.alt_text || data.product.title}
										class="h-full w-full object-cover"
									/>
								{:else}
									<div
										class="flex h-full w-full items-center justify-center p-2 text-center text-[11px] text-muted uppercase"
									>
										{item.status}
									</div>
								{/if}
							</div>

							<div class="flex-1 space-y-4">
								<div class="flex flex-wrap items-center justify-between gap-2">
									<div class="flex flex-wrap items-center gap-2">
										<span
											class={`rounded-sm px-2 py-0.5 text-[11px] tracking-wider uppercase ${
												item.status === 'ready'
													? 'bg-ink text-ivory'
													: item.status === 'failed'
														? 'bg-terracotta/15 text-terracotta-deep'
														: 'bg-linen text-ink'
											}`}
										>
											{item.status}
										</span>
										{#if item.is_primary}
											<span
												class="rounded-sm border border-ink px-2 py-0.5 text-[11px] tracking-wider text-ink uppercase"
											>
												Primary
											</span>
										{/if}
										{#if item.color_name}
											<span class="text-xs text-muted">&bull; {item.color_name}</span>
										{:else}
											<span class="text-xs text-muted">&bull; Shared across colours</span>
										{/if}
									</div>

									<div class="text-xs text-muted">
										{#if item.width && item.height}
											{item.width}&times;{item.height}px
										{/if}
										{#if item.lg_bytes}
											&bull; {Math.round(item.lg_bytes / 1024)} KB (1400w WebP)
										{/if}
									</div>
								</div>

								{#if item.status === 'failed' && item.error_message}
									<p class="text-xs text-terracotta-deep">{item.error_message}</p>
								{/if}

								{#if canWriteCatalog}
									<form
										method="POST"
										action="?/updateMedia"
										{@attach enhance(handleSubmit)}
										class="grid gap-3 sm:grid-cols-[1.4fr_1fr_84px_auto_auto]"
									>
										<input type="hidden" name="media_id" value={item.id} />

										<input
											aria-label="Alt text"
											name="alt_text"
											type="text"
											maxlength="220"
											value={item.alt_text}
											placeholder="Alt text..."
											class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-xs text-ink"
										/>

										<select
											aria-label="Colourway"
											name="color_name"
											value={item.color_name ?? ''}
											class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-xs text-ink"
										>
											<option value="">All colours</option>
											{#each uniqueColors as cName (cName)}
												<option value={cName}>{cName}</option>
											{/each}
										</select>

										<input
											aria-label="Sort order"
											name="sort_order"
											type="number"
											value={item.sort_order}
											class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-2.5 text-xs text-ink"
										/>

										<label class="inline-flex min-h-11 items-center gap-1.5 text-xs text-ink">
											<input
												type="checkbox"
												name="is_primary"
												checked={item.is_primary}
												class="h-4 w-4 accent-terracotta-deep"
											/>
											Primary
										</label>

										<button
											type="submit"
											disabled={submitting}
											class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium text-ink hover:bg-ink hover:text-ivory"
										>
											Save
										</button>
									</form>

									<div class="flex flex-wrap items-center gap-2 pt-1">
										{#if idx > 0}
											<form method="POST" action="?/moveMedia" {@attach enhance(handleSubmit)}>
												<input
													type="hidden"
													name="ordered_ids"
													value={buildSwappedOrderIds(idx, -1)}
												/>
												<button
													type="submit"
													disabled={submitting}
													class="inline-flex min-h-11 items-center rounded-sm border border-stone px-3 text-xs text-ink hover:border-ink"
												>
													Move up
												</button>
											</form>
										{/if}
										{#if idx + 1 < data.product.media.length}
											<form method="POST" action="?/moveMedia" {@attach enhance(handleSubmit)}>
												<input
													type="hidden"
													name="ordered_ids"
													value={buildSwappedOrderIds(idx, 1)}
												/>
												<button
													type="submit"
													disabled={submitting}
													class="inline-flex min-h-11 items-center rounded-sm border border-stone px-3 text-xs text-ink hover:border-ink"
												>
													Move down
												</button>
											</form>
										{/if}
										<form method="POST" action="?/deleteMedia" {@attach enhance(handleSubmit)}>
											<input type="hidden" name="media_id" value={item.id} />
											<button
												type="submit"
												disabled={submitting}
												class="inline-flex min-h-11 items-center rounded-sm border border-terracotta/40 px-3 text-xs text-terracotta-deep hover:bg-terracotta/10"
											>
												Delete photo
											</button>
										</form>
									</div>
								{/if}
							</div>
						</div>
					</li>
				{/each}
			</ul>
		{/if}
	</section>
</section>
