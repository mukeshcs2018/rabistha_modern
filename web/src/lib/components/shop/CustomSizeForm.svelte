<script lang="ts">
	import type { ApiSchemas } from '#lib/api/client.ts';
	import { formatInrFromPaise } from '#lib/utils/format.ts';
	import {
		CUSTOM_LEAD_TIME_DAYS,
		MEASUREMENT_FIELDS,
		XL_CUTOFF_INCHES,
		computeCustomUnitPricePaise,
		type CustomMeasurements
	} from '#lib/utils/measurements.ts';

	type Profile = ApiSchemas['CustomerMeasurementProfileDto'];

	interface Props {
		basePricePaise: number;
		profiles?: Profile[];
		fieldErrors?: Record<string, string[] | undefined> | null;
		initialMeasurements?: Partial<CustomMeasurements>;
		initialNote?: string;
	}

	let {
		basePricePaise,
		profiles = [],
		fieldErrors = null,
		initialMeasurements = {},
		initialNote = ''
	}: Props = $props();

	function initialFieldValues(
		seed: Partial<CustomMeasurements>
	): Record<keyof CustomMeasurements, string> {
		return {
			bust_in: seed.bust_in != null ? String(seed.bust_in) : '',
			waist_in: seed.waist_in != null ? String(seed.waist_in) : '',
			hip_in: seed.hip_in != null ? String(seed.hip_in) : '',
			shoulder_in: seed.shoulder_in != null ? String(seed.shoulder_in) : '',
			sleeve_length_in: seed.sleeve_length_in != null ? String(seed.sleeve_length_in) : '',
			top_length_in: seed.top_length_in != null ? String(seed.top_length_in) : '',
			bottom_length_in: seed.bottom_length_in != null ? String(seed.bottom_length_in) : ''
		};
	}

	let values = $state<Record<keyof CustomMeasurements, string>>(
		(() => initialFieldValues(initialMeasurements))()
	);
	let note = $state((() => initialNote)());
	let selectedProfileId = $state('');

	function applyProfile(profileId: string) {
		selectedProfileId = profileId;
		const match = profiles.find((p) => p.id === profileId);
		if (!match) return;
		values = {
			bust_in: String(match.bust_in),
			waist_in: String(match.waist_in),
			hip_in: String(match.hip_in),
			shoulder_in: String(match.shoulder_in),
			sleeve_length_in: String(match.sleeve_length_in),
			top_length_in: String(match.top_length_in),
			bottom_length_in: String(match.bottom_length_in)
		};
	}

	let livePricing = $derived.by(() => {
		const bust = Number(values.bust_in);
		const waist = Number(values.waist_in);
		const hip = Number(values.hip_in);
		if (!Number.isFinite(bust) || !Number.isFinite(waist) || !Number.isFinite(hip)) {
			return null;
		}
		if (!values.bust_in.trim() || !values.waist_in.trim() || !values.hip_in.trim()) {
			return null;
		}
		return computeCustomUnitPricePaise(basePricePaise, {
			bust_in: bust,
			waist_in: waist,
			hip_in: hip
		});
	});

	function getFieldError(key: string): string | null {
		if (!fieldErrors) return null;
		const msgs = fieldErrors[`measurements.${key}`] ?? fieldErrors[key];
		return msgs && msgs.length > 0 ? (msgs[0] ?? null) : null;
	}
</script>

<div class="space-y-4 rounded-sm border border-stone bg-linen/65 p-4 sm:p-5">
	<div class="flex flex-col gap-1 sm:flex-row sm:items-center sm:justify-between">
		<div>
			<p class="text-xs font-medium tracking-wider text-ink uppercase">
				Custom Measurements (Inches &mdash; All 7 Required)
			</p>
			<p class="mt-0.5 text-xs text-muted">
				Made to order: allow {CUSTOM_LEAD_TIME_DAYS.min}&ndash;{CUSTOM_LEAD_TIME_DAYS.max} extra business
				days.
			</p>
		</div>
		{#if livePricing}
			<span
				class={`inline-flex shrink-0 items-center rounded-sm px-2.5 py-1 text-xs font-medium ${
					livePricing.isAboveXl
						? 'bg-terracotta/15 text-terracotta-deep'
						: 'border border-stone bg-ivory text-ink'
				}`}
			>
				{livePricing.isAboveXl
					? `Above XL (+15%): ${formatInrFromPaise(livePricing.unitPricePaise)}`
					: `S–XL Base Price: ${formatInrFromPaise(livePricing.unitPricePaise)}`}
			</span>
		{:else}
			<span class="text-[11px] text-muted">
				S–XL fit (Bust &le;{XL_CUTOFF_INCHES.bust_in}&Prime;, Waist &le;{XL_CUTOFF_INCHES.waist_in}&Prime;,
				Hip &le;{XL_CUTOFF_INCHES.hip_in}&Prime;) keeps base price; above XL adds +15%.
			</span>
		{/if}
	</div>

	{#if profiles.length > 0}
		<div class="space-y-1.5">
			<label
				for="saved-measurement-profile"
				class="block text-xs tracking-wider text-muted uppercase"
			>
				Load saved measurement profile
			</label>
			<select
				id="saved-measurement-profile"
				value={selectedProfileId}
				onchange={(e) => applyProfile(e.currentTarget.value)}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
			>
				<option value="">Enter measurements manually</option>
				{#each profiles as prof (prof.id)}
					<option value={prof.id}>
						{prof.label} (Bust {prof.bust_in}&Prime; / Waist {prof.waist_in}&Prime; / Hip {prof.hip_in}&Prime;)
					</option>
				{/each}
			</select>
		</div>
	{/if}

	<div class="grid gap-3.5 sm:grid-cols-2">
		{#each MEASUREMENT_FIELDS as field (field.key)}
			<div class="space-y-1">
				<label for={`cm-${field.key}`} class="block text-xs tracking-wider text-ink uppercase">
					{field.label} <span class="text-terracotta-deep">*</span>
				</label>
				<input
					id={`cm-${field.key}`}
					name={field.key}
					type="number"
					inputmode="decimal"
					step="0.25"
					min={field.min}
					max={field.max}
					required
					placeholder={field.placeholder}
					bind:value={values[field.key]}
					aria-invalid={getFieldError(field.key) ? 'true' : undefined}
					aria-describedby={`cm-${field.key}-hint`}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				/>
				{#if getFieldError(field.key)}
					<p class="text-xs text-terracotta-deep">{getFieldError(field.key)}</p>
				{:else}
					<p id={`cm-${field.key}-hint`} class="text-[11px] text-muted">{field.hint}</p>
				{/if}
			</div>
		{/each}
	</div>

	<div class="space-y-1">
		<label for="cm-custom-note" class="block text-xs tracking-wider text-muted uppercase">
			Tailoring note (optional, max 300 chars)
		</label>
		<textarea
			id="cm-custom-note"
			name="custom_note"
			rows="2"
			maxlength="300"
			placeholder="Preferred neckline depth, sleeve ease, or drape preference..."
			bind:value={note}
			class="w-full rounded-sm border border-stone bg-ivory p-3 text-sm text-ink focus:border-ink focus:outline-none"
		></textarea>
		{#if getFieldError('custom_note')}
			<p class="text-xs text-terracotta-deep">{getFieldError('custom_note')}</p>
		{/if}
	</div>
</div>
