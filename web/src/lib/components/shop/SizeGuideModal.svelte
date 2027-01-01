<script lang="ts">
	import {
		CUSTOM_LEAD_TIME_DAYS,
		STANDARD_SIZE_CHART_INCHES,
		XL_CUTOFF_INCHES
	} from '#lib/utils/measurements.ts';

	interface Props {
		open: boolean;
		allowCustomSize: boolean;
		onClose: () => void;
	}

	let { open, allowCustomSize, onClose }: Props = $props();

	function handleKeydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && open) {
			onClose();
		}
	}
</script>

<svelte:window onkeydown={handleKeydown} />

{#if open}
	<div
		role="dialog"
		aria-modal="true"
		aria-labelledby="size-guide-title"
		class="fixed inset-0 z-50 flex items-center justify-center bg-ink/55 p-4"
	>
		<div
			class="max-h-[90vh] w-full max-w-2xl overflow-y-auto rounded-md border border-stone bg-ivory p-6 shadow-xl sm:p-8"
		>
			<div class="flex items-start justify-between gap-4 border-b border-stone pb-4">
				<div>
					<p class="text-xs tracking-[0.2em] text-terracotta uppercase">Garment Fit Guide</p>
					<h2 id="size-guide-title" class="mt-1 font-serif text-2xl text-ink">
						Body Measurements (Inches)
					</h2>
				</div>
				<button
					type="button"
					onclick={onClose}
					class="inline-flex min-h-11 min-w-11 items-center justify-center rounded-sm border border-stone px-3 text-xs tracking-wider text-ink uppercase hover:border-ink"
				>
					Close
				</button>
			</div>

			<div class="mt-5 overflow-x-auto">
				<table class="w-full border-collapse text-left text-sm">
					<thead>
						<tr class="border-b border-stone text-xs tracking-wider text-muted uppercase">
							<th class="py-2.5 pr-4">Size</th>
							<th class="py-2.5 pr-4">Bust (in)</th>
							<th class="py-2.5 pr-4">Waist (in)</th>
							<th class="py-2.5 pr-4">Hip (in)</th>
							<th class="py-2.5">Shoulder (in)</th>
						</tr>
					</thead>
					<tbody class="divide-y divide-stone/60">
						{#each STANDARD_SIZE_CHART_INCHES as row (row.size)}
							<tr>
								<td class="py-2.5 pr-4 font-medium text-ink">{row.size}</td>
								<td class="py-2.5 pr-4 text-ink">{row.bust}&Prime;</td>
								<td class="py-2.5 pr-4 text-ink">{row.waist}&Prime;</td>
								<td class="py-2.5 pr-4 text-ink">{row.hip}&Prime;</td>
								<td class="py-2.5 text-ink">{row.shoulder}&Prime;</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>

			<div
				class="mt-5 space-y-2 rounded-sm border border-stone bg-linen/70 p-4 text-xs leading-relaxed text-muted"
			>
				<p class="font-medium text-ink">Pricing &amp; Tailoring Policy</p>
				<p>
					Standard sizes <strong class="text-ink">S through XL</strong> share the base price. Sizes
					above XL (<strong class="text-ink">XXL</strong> and made-to-measure garments exceeding
					Bust {XL_CUTOFF_INCHES.bust_in}&Prime;, Waist {XL_CUTOFF_INCHES.waist_in}&Prime;, or Hip
					{XL_CUTOFF_INCHES.hip_in}&Prime;) carry a <strong class="text-ink">+15%</strong> surcharge.
				</p>
				{#if allowCustomSize}
					<p>
						Custom-sized orders are made to order in your exact inches and require
						<strong class="text-ink">
							{CUSTOM_LEAD_TIME_DAYS.min}&ndash;{CUSTOM_LEAD_TIME_DAYS.max} extra business days
						</strong>
						before dispatch.
					</p>
				{/if}
			</div>
		</div>
	</div>
{/if}
