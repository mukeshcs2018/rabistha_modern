<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatInrFromPaise, formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let submitting = $state(false);

	let canWriteCatalog = $derived(data.user.permissions.includes('catalog:write'));

	const handleSubmit: SubmitFunction = () => {
		submitting = true;
		return async ({ update }) => {
			submitting = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Catalog & Pricing — Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-10 px-6 py-12 sm:px-8">
	<div class="space-y-2">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Studio Admin</p>
		<h1 class="font-serif text-3xl tracking-tight">Catalog &amp; Pricing</h1>
		<p class="text-sm text-muted">
			Manage draft and published silhouettes, mandatory Legal Metrology disclosures, and variant
			inventory.
		</p>
	</div>

	{#if !data.allowed}
		<div class="rounded-md border border-stone bg-linen/60 p-6 text-sm text-muted">
			Your current account role does not include <code>catalog:read</code> permission.
		</div>
	{:else}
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

		{#if canWriteCatalog}
			<section class="rounded-md border border-stone bg-linen/50 p-6">
				<h2 class="font-serif text-xl text-ink">Create New Product Draft</h2>
				<p class="mt-1 text-xs text-muted">
					New items start in <strong>draft</strong> status until Legal Metrology disclosures and at least
					one active variant are completed.
				</p>

				<form
					method="POST"
					action="?/createProduct"
					{@attach enhance(handleSubmit)}
					class="mt-5 grid gap-4 sm:grid-cols-2"
				>
					<div class="space-y-1.5">
						<label
							for="new-prod-category"
							class="block text-xs tracking-wider text-muted uppercase"
						>
							Collection
						</label>
						<select
							id="new-prod-category"
							name="category_id"
							required
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						>
							{#each data.categories as cat (cat.id)}
								<option value={cat.id}>
									{cat.name}{cat.is_active ? '' : ' (hidden)'}
								</option>
							{/each}
						</select>
					</div>

					<div class="space-y-1.5">
						<label for="new-prod-title" class="block text-xs tracking-wider text-muted uppercase">
							Title
						</label>
						<input
							id="new-prod-title"
							name="title"
							type="text"
							required
							placeholder="Noor Ivory Linen Co-ord Set"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
					</div>

					<div class="space-y-1.5">
						<label for="new-prod-slug" class="block text-xs tracking-wider text-muted uppercase">
							URL Slug
						</label>
						<input
							id="new-prod-slug"
							name="slug"
							type="text"
							required
							pattern="^[a-z0-9]+(?:-[a-z0-9]+)*$"
							placeholder="noor-ivory-linen-co-ord-set"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
					</div>

					<div class="space-y-1.5">
						<label for="new-prod-fabric" class="block text-xs tracking-wider text-muted uppercase">
							Fabric summary (optional)
						</label>
						<input
							id="new-prod-fabric"
							name="fabric"
							type="text"
							placeholder="100% Handwoven European Linen"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
					</div>

					<div class="space-y-1.5 sm:col-span-2">
						<label
							for="new-prod-subtitle"
							class="block text-xs tracking-wider text-muted uppercase"
						>
							Subtitle (optional)
						</label>
						<input
							id="new-prod-subtitle"
							name="subtitle"
							type="text"
							placeholder="Relaxed tailored tunic and wide trousers with tonal resham work"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
					</div>

					<div class="flex flex-wrap items-center justify-between gap-4 sm:col-span-2">
						<label class="inline-flex min-h-11 items-center gap-2 text-sm text-ink">
							<input
								type="checkbox"
								name="allow_custom_size"
								class="h-4 w-4 accent-terracotta-deep"
							/>
							Offer custom size option
						</label>

						<button
							type="submit"
							disabled={submitting || data.categories.length === 0}
							class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep disabled:opacity-50"
						>
							Create draft &amp; edit
						</button>
					</div>
				</form>
			</section>
		{/if}

		<section class="space-y-4">
			<div class="flex flex-wrap items-baseline justify-between gap-2">
				<h2 class="font-serif text-2xl text-ink">Products</h2>
			</div>

			<form
				method="GET"
				action={resolve('/admin/catalog')}
				class="grid gap-4 rounded-md border border-stone bg-linen/50 p-5 sm:grid-cols-[1.5fr_1fr_1fr_auto]"
			>
				<div class="space-y-1.5">
					<label for="prod-filter-q" class="block text-xs tracking-wider text-muted uppercase">
						Search title or slug
					</label>
					<input
						id="prod-filter-q"
						name="q"
						type="search"
						value={data.filters.q}
						placeholder="noor, linen..."
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="prod-filter-cat" class="block text-xs tracking-wider text-muted uppercase">
						Collection
					</label>
					<select
						id="prod-filter-cat"
						name="category_id"
						value={data.filters.categoryId}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					>
						<option value="">All collections</option>
						{#each data.categories as cat (cat.id)}
							<option value={cat.id}>{cat.name}</option>
						{/each}
					</select>
				</div>

				<div class="space-y-1.5">
					<label for="prod-filter-status" class="block text-xs tracking-wider text-muted uppercase">
						Status
					</label>
					<select
						id="prod-filter-status"
						name="status"
						value={data.filters.status}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					>
						<option value="">All statuses</option>
						<option value="draft">Draft</option>
						<option value="published">Published</option>
						<option value="archived">Archived</option>
					</select>
				</div>

				<div class="flex items-end">
					<button
						type="submit"
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep"
					>
						Filter
					</button>
				</div>
			</form>

			{#if data.products.length === 0}
				<p class="rounded-md border border-stone bg-linen/40 p-6 text-sm text-muted">
					No products matched these filters.
				</p>
			{:else}
				<ul class="space-y-3">
					{#each data.products as prod (prod.id)}
						<li class="rounded-md border border-stone bg-ivory p-5">
							<div class="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
								<div class="space-y-1">
									<div class="flex flex-wrap items-center gap-2">
										<a
											href={resolve('/admin/catalog/[id]', { id: prod.id })}
											class="font-serif text-lg text-ink underline-offset-4 hover:text-terracotta-deep hover:underline"
										>
											{prod.title}
										</a>
										<span
											class={`rounded-sm px-2 py-0.5 text-[11px] tracking-wider uppercase ${
												prod.status === 'published'
													? 'bg-ink text-ivory'
													: prod.status === 'archived'
														? 'border border-stone text-muted'
														: 'bg-linen text-ink'
											}`}
										>
											{prod.status}
										</span>
										{#if prod.is_featured}
											<span
												class="rounded-sm border border-terracotta/40 px-2 py-0.5 text-[11px] tracking-wider text-terracotta-deep uppercase"
											>
												Featured
											</span>
										{/if}
									</div>

									<p class="text-xs text-muted">
										{prod.category_name} &bull; <code>/products/{prod.slug}</code> &bull;
										{prod.active_variant_count} active variants &bull;
										{prod.ready_media_count} ready photos
										{#if prod.min_price_paise != null}
											&bull; From {formatInrFromPaise(prod.min_price_paise)}
										{/if}
									</p>

									{#if !prod.compliance.publishable}
										<p class="text-xs text-terracotta-deep">
											Missing before publish: {prod.compliance.missing_fields.join(', ')}
										</p>
									{/if}
									<p class="text-[11px] text-muted">
										Updated {formatKolkataDateTime(prod.updated_at)}
									</p>
								</div>

								<a
									href={resolve('/admin/catalog/[id]', { id: prod.id })}
									class="inline-flex min-h-11 shrink-0 items-center rounded-sm border border-ink px-4 text-xs font-medium text-ink hover:bg-ink hover:text-ivory"
								>
									Manage product
								</a>
							</div>
						</li>
					{/each}
				</ul>

				{#if data.nextCursor}
					<form method="GET" action={resolve('/admin/catalog')} class="pt-2">
						{#if data.filters.q}
							<input type="hidden" name="q" value={data.filters.q} />
						{/if}
						{#if data.filters.categoryId}
							<input type="hidden" name="category_id" value={data.filters.categoryId} />
						{/if}
						{#if data.filters.status}
							<input type="hidden" name="status" value={data.filters.status} />
						{/if}
						<input type="hidden" name="cursor" value={data.nextCursor} />
						<button
							type="submit"
							class="inline-flex min-h-11 items-center rounded-sm border border-ink px-5 text-sm font-medium text-ink hover:bg-ink hover:text-ivory"
						>
							Next page
						</button>
					</form>
				{/if}
			{/if}
		</section>

		<section class="space-y-4 border-t border-stone pt-8">
			<h2 class="font-serif text-2xl text-ink">Collections</h2>
			<div class="grid gap-3 sm:grid-cols-2">
				{#each data.categories as cat (cat.id)}
					<div
						class="flex items-start justify-between gap-4 rounded-md border border-stone bg-ivory p-4"
					>
						<div class="space-y-1">
							<p class="font-medium text-ink">{cat.name}</p>
							<p class="text-xs text-muted">
								<code>/collections/{cat.slug}</code> &bull; Order {cat.sort_order} &bull;
								{cat.is_active ? 'Visible' : 'Hidden'}
							</p>
							{#if cat.description}
								<p class="text-xs text-muted">{cat.description}</p>
							{/if}
						</div>

						{#if canWriteCatalog}
							<form method="POST" action="?/toggleCategory" {@attach enhance(handleSubmit)}>
								<input type="hidden" name="category_id" value={cat.id} />
								<input type="hidden" name="next_active" value={cat.is_active ? 'false' : 'true'} />
								<button
									type="submit"
									disabled={submitting}
									class="inline-flex min-h-11 items-center rounded-sm border border-stone px-3 text-xs text-ink hover:border-ink"
								>
									{cat.is_active ? 'Hide' : 'Show'}
								</button>
							</form>
						{/if}
					</div>
				{/each}
			</div>

			{#if canWriteCatalog}
				<form
					method="POST"
					action="?/createCategory"
					{@attach enhance(handleSubmit)}
					class="grid gap-4 rounded-md border border-stone bg-linen/40 p-5 sm:grid-cols-2"
				>
					<h3 class="font-serif text-lg text-ink sm:col-span-2">Add Collection</h3>
					<div class="space-y-1.5">
						<label for="cat-name" class="block text-xs tracking-wider text-muted uppercase">
							Name
						</label>
						<input
							id="cat-name"
							name="name"
							type="text"
							required
							placeholder="Festive Kurtas"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
					</div>
					<div class="space-y-1.5">
						<label for="cat-slug" class="block text-xs tracking-wider text-muted uppercase">
							Slug
						</label>
						<input
							id="cat-slug"
							name="slug"
							type="text"
							required
							pattern="^[a-z0-9]+(?:-[a-z0-9]+)*$"
							placeholder="festive-kurtas"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
					</div>
					<div class="space-y-1.5">
						<label for="cat-desc" class="block text-xs tracking-wider text-muted uppercase">
							Description
						</label>
						<input
							id="cat-desc"
							name="description"
							type="text"
							placeholder="Breathable handloom silhouettes"
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
					</div>
					<div class="flex items-end gap-3">
						<div class="flex-1 space-y-1.5">
							<label for="cat-sort" class="block text-xs tracking-wider text-muted uppercase">
								Sort Order
							</label>
							<input
								id="cat-sort"
								name="sort_order"
								type="number"
								value="5"
								class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
							/>
						</div>
						<button
							type="submit"
							disabled={submitting}
							class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep"
						>
							Add
						</button>
					</div>
				</form>
			{/if}
		</section>
	{/if}
</section>
