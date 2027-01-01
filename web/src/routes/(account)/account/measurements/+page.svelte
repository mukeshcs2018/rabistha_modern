<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatPageTitle } from '#lib/utils/format.ts';
	import { MEASUREMENT_FIELDS, XL_CUTOFF_INCHES } from '#lib/utils/measurements.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let submitting = $state(false);

	function fieldError(name: string): string | null {
		const fields = form && 'fields' in form ? form.fields : null;
		if (!fields || typeof fields !== 'object') return null;
		const map = fields as Record<string, string[] | undefined>;
		const msgs = map[`measurements.${name}`] ?? map[name];
		return msgs && msgs.length > 0 ? (msgs[0] ?? null) : null;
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
	<title>{formatPageTitle('Saved Measurements')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-14 sm:px-8">
	<div
		class="flex flex-col gap-4 border-b border-stone pb-6 sm:flex-row sm:items-end sm:justify-between"
	>
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Custom Tailoring</p>
			<h1 class="font-serif text-3xl tracking-tight text-ink">Saved Measurements</h1>
			<p class="text-sm text-muted">
				Save measurements in inches for one-click made-to-order tailoring (max 10 profiles).
			</p>
		</div>

		<a
			href={resolve('/(account)/account')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; Back to account
		</a>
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

	<div class="grid gap-8 lg:grid-cols-[1fr_1.1fr] lg:items-start">
		<div class="space-y-4">
			<h2 class="font-serif text-2xl text-ink">Your Profiles</h2>
			{#if data.profiles.length === 0}
				<div class="rounded-md border border-stone bg-linen/50 p-6 text-sm text-muted">
					No saved measurements yet. Add one on the right to prefill future Custom Size orders.
				</div>
			{:else}
				<div class="space-y-4">
					{#each data.profiles as prof (prof.id)}
						<article class="rounded-md border border-stone bg-ivory p-5">
							<div class="flex items-start justify-between gap-3">
								<div>
									<h3 class="font-serif text-lg text-ink">{prof.label}</h3>
									<span
										class={`mt-1 inline-flex rounded-sm px-2 py-0.5 text-[11px] font-medium ${
											prof.is_above_xl
												? 'bg-terracotta/15 text-terracotta-deep'
												: 'border border-stone bg-linen text-ink'
										}`}
									>
										{prof.is_above_xl ? '+15% Above XL Fit' : 'Within S–XL Fit'}
									</span>
								</div>

								<form method="POST" action="?/deleteProfile" {@attach enhance(handleSubmit)}>
									<input type="hidden" name="profile_id" value={prof.id} />
									<button
										type="submit"
										disabled={submitting}
										class="inline-flex min-h-11 items-center text-xs tracking-wider text-muted uppercase underline underline-offset-4 hover:text-terracotta-deep"
									>
										Remove
									</button>
								</form>
							</div>

							<dl
								class="mt-4 grid grid-cols-2 gap-x-4 gap-y-2 border-t border-stone/70 pt-3 text-xs sm:grid-cols-3"
							>
								<div>
									<dt class="text-muted">Bust</dt>
									<dd class="font-medium text-ink">{prof.bust_in}&Prime;</dd>
								</div>
								<div>
									<dt class="text-muted">Waist</dt>
									<dd class="font-medium text-ink">{prof.waist_in}&Prime;</dd>
								</div>
								<div>
									<dt class="text-muted">Hip</dt>
									<dd class="font-medium text-ink">{prof.hip_in}&Prime;</dd>
								</div>
								<div>
									<dt class="text-muted">Shoulder</dt>
									<dd class="font-medium text-ink">{prof.shoulder_in}&Prime;</dd>
								</div>
								<div>
									<dt class="text-muted">Sleeve</dt>
									<dd class="font-medium text-ink">{prof.sleeve_length_in}&Prime;</dd>
								</div>
								<div>
									<dt class="text-muted">Top</dt>
									<dd class="font-medium text-ink">{prof.top_length_in}&Prime;</dd>
								</div>
								<div>
									<dt class="text-muted">Bottom</dt>
									<dd class="font-medium text-ink">{prof.bottom_length_in}&Prime;</dd>
								</div>
							</dl>
						</article>
					{/each}
				</div>
			{/if}
		</div>

		<form
			method="POST"
			action="?/createProfile"
			{@attach enhance(handleSubmit)}
			class="space-y-5 rounded-md border border-stone bg-linen/60 p-6"
		>
			<div class="space-y-1">
				<h2 class="font-serif text-2xl text-ink">Add Measurement Profile</h2>
				<p class="text-xs text-muted">
					All 7 measurements in inches. Above XL (Bust &gt;{XL_CUTOFF_INCHES.bust_in}&Prime;, Waist
					&gt;{XL_CUTOFF_INCHES.waist_in}&Prime;, or Hip &gt;{XL_CUTOFF_INCHES.hip_in}&Prime;)
					carries a +15% custom-tailoring surcharge.
				</p>
			</div>

			<div class="space-y-1.5">
				<label for="profile-label" class="block text-xs tracking-wider text-ink uppercase">
					Profile label <span class="text-terracotta-deep">*</span>
				</label>
				<input
					id="profile-label"
					name="label"
					type="text"
					required
					maxlength="80"
					value={form && 'label' in form && typeof form.label === 'string' ? form.label : ''}
					placeholder="e.g., Festive Fit, Office Kurtas"
					aria-invalid={fieldError('label') ? 'true' : undefined}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				/>
				{#if fieldError('label')}
					<p class="text-xs text-terracotta-deep">{fieldError('label')}</p>
				{/if}
			</div>

			<div class="grid gap-3.5 sm:grid-cols-2">
				{#each MEASUREMENT_FIELDS as field (field.key)}
					<div class="space-y-1">
						<label
							for={`acct-${field.key}`}
							class="block text-xs tracking-wider text-ink uppercase"
						>
							{field.label} <span class="text-terracotta-deep">*</span>
						</label>
						<input
							id={`acct-${field.key}`}
							name={field.key}
							type="number"
							inputmode="decimal"
							step="0.25"
							min={field.min}
							max={field.max}
							required
							placeholder={field.placeholder}
							aria-invalid={fieldError(field.key) ? 'true' : undefined}
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
						/>
						{#if fieldError(field.key)}
							<p class="text-xs text-terracotta-deep">{fieldError(field.key)}</p>
						{/if}
					</div>
				{/each}
			</div>

			<button
				type="submit"
				disabled={submitting}
				class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-6 text-sm font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep disabled:opacity-60"
			>
				{submitting ? 'Saving...' : 'Save Measurement Profile'}
			</button>
		</form>
	</div>
</section>
