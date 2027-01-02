<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import type { ApiSchemas } from '#lib/api/client.ts';
	import { createApiClient, extractApiError } from '#lib/api/client.ts';
	import { formatInrFromPaise, formatKolkataDateTime } from '#lib/utils/format.ts';
	import {
		formatReturnReasonLabel,
		formatReturnStatusLabel,
		validateReturnPhotoFiles
	} from '#lib/utils/returns.ts';

	interface Props {
		order: ApiSchemas['OrderDetailDto'];
		settings: ApiSchemas['ReturnSettingsDto'];
		actionForm: Record<string, unknown> | null;
	}

	let { order, settings, actionForm }: Props = $props();

	let busy = $state(false);
	let uploadStage = $state<string | null>(null);
	let clientError = $state<string | null>(null);
	let selectedFiles = $state<File[]>([]);
	let presignedPhotoIds = $state<string[]>([]);
	let fileInputEl = $state<HTMLInputElement | null>(null);

	let returnableItems = $derived(
		order.items.map((item) => ({
			item,
			remaining: Math.max(0, item.quantity - item.refunded_qty - (item.active_return_qty ?? 0))
		}))
	);
	let hasAnyRemaining = $derived(returnableItems.some((entry) => entry.remaining > 0));
	let eligibleSingleCount = $derived(returnableItems.filter((entry) => entry.remaining > 0).length);
	let existingReturns = $derived(order.returns ?? []);

	let formErrorMessage = $derived(
		actionForm && actionForm.action === 'submitReturn' && typeof actionForm.message === 'string'
			? actionForm.message
			: null
	);

	function handleFileChange(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const files = input.files ? Array.from(input.files) : [];
		selectedFiles = files;
		presignedPhotoIds = [];
		clientError =
			files.length > 0 ? validateReturnPhotoFiles(files, settings.max_photos_per_return) : null;
	}

	async function presignAndUploadToR2(files: readonly File[]): Promise<string[]> {
		const api = createApiClient({ baseUrl: '' });
		const uploadedIds: string[] = [];

		for (let idx = 0; idx < files.length; idx += 1) {
			const file = files[idx];
			uploadStage = `Securing private upload (${idx + 1}/${files.length})...`;

			const contentType = file.type.trim().toLowerCase() || 'image/jpeg';
			const {
				data,
				error: apiErr,
				response
			} = await api.POST('/api/v1/returns/photos/presign', {
				body: {
					order_id: order.id,
					content_type: contentType,
					byte_size: file.size
				}
			});
			if (!response.ok || !data) {
				const parsed = extractApiError(apiErr, 'Failed to prepare private photo upload.');
				throw new Error(parsed.message);
			}

			uploadStage = `Uploading photo ${idx + 1}/${files.length} directly to private storage...`;
			const putHeaders: Record<string, string> = {};
			for (const [key, val] of Object.entries(data.required_headers ?? {})) {
				const lower = key.toLowerCase();
				if (lower !== 'content-length' && lower !== 'host') {
					putHeaders[key] = val;
				}
			}
			if (!putHeaders['Content-Type'] && !putHeaders['content-type']) {
				putHeaders['Content-Type'] = contentType;
			}

			const putRes = await fetch(data.upload_url, {
				method: 'PUT',
				headers: putHeaders,
				body: file
			});
			if (!putRes.ok) {
				throw new Error(`Direct upload failed with HTTP ${putRes.status}. Please retry.`);
			}

			uploadedIds.push(data.photo_id);
		}

		return uploadedIds;
	}

	const handleSubmitReturn: SubmitFunction = async ({ formData, cancel }) => {
		clientError = null;

		if (presignedPhotoIds.length === 0) {
			const err = validateReturnPhotoFiles(selectedFiles, settings.max_photos_per_return);
			if (err) {
				clientError = err;
				cancel();
				return;
			}
		}

		busy = true;
		try {
			if (settings.private_storage_mode === 'r2' && presignedPhotoIds.length === 0) {
				const uploadedIds = await presignAndUploadToR2(selectedFiles);
				presignedPhotoIds = uploadedIds;
				formData.set('presigned_photo_ids', uploadedIds.join(','));
				formData.delete('photos');
			}
			uploadStage = 'Submitting return request...';
		} catch (e) {
			clientError = e instanceof Error ? e.message : 'Unable to upload evidence photos.';
			busy = false;
			uploadStage = null;
			cancel();
			return;
		}

		return async ({ update }) => {
			busy = false;
			uploadStage = null;
			if (fileInputEl) {
				fileInputEl.value = '';
			}
			selectedFiles = [];
			await update();
		};
	};
</script>

<section class="space-y-6 rounded-md border border-stone bg-linen/40 p-6">
	<div class="flex flex-wrap items-start justify-between gap-4 border-b border-stone pb-4">
		<div class="space-y-1">
			<p class="text-xs tracking-[0.2em] text-terracotta uppercase">Returns &amp; Quality Care</p>
			<h2 class="font-serif text-xl text-ink">Defective or Torn Item Returns</h2>
			<p class="text-xs leading-relaxed text-muted">
				Returns are accepted within <strong>{settings.return_window_days} days</strong> of delivery
				for defective or torn garments only (with 1 to {settings.max_photos_per_return} clear evidence
				photos).
			</p>
		</div>

		<a
			href={resolve('/(account)/account/returns')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone bg-ivory px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			All My Returns
		</a>
	</div>

	{#if order.status !== 'delivered'}
		<p class="text-xs text-muted">
			Return requests open once your parcel is marked <strong>Delivered</strong>.
		</p>
	{:else if order.return_eligible_until}
		<div class="rounded-sm border border-stone bg-ivory px-4 py-3 text-xs text-ink">
			{#if order.return_eligible_now}
				Return window open until
				<span class="font-medium">{formatKolkataDateTime(order.return_eligible_until)}</span>.
			{:else}
				The {settings.return_window_days}-day return window closed on
				<span class="font-medium">{formatKolkataDateTime(order.return_eligible_until)}</span>.
			{/if}
		</div>
	{/if}

	{#if existingReturns.length > 0}
		<div class="space-y-3">
			<h3 class="text-xs tracking-wider text-muted uppercase">Submitted Return Requests</h3>
			<div class="space-y-2.5">
				{#each existingReturns as ret (ret.id)}
					<div
						class="flex flex-wrap items-center justify-between gap-3 rounded-sm border border-stone bg-ivory p-4 text-xs"
					>
						<div class="space-y-1">
							<div class="flex flex-wrap items-center gap-2">
								<span class="font-mono font-medium text-ink">{ret.return_number}</span>
								<span class="rounded-sm border border-stone bg-linen px-2 py-0.5 text-ink">
									{formatReturnStatusLabel(ret.status)}
								</span>
							</div>
							<p class="text-muted">
								{formatReturnReasonLabel(ret.reason_category)} &bull; {ret.item_count}
								{ret.item_count === 1 ? 'item' : 'items'} &bull; {ret.photo_count}
								{ret.photo_count === 1 ? 'photo' : 'photos'} &bull; Requested
								{formatKolkataDateTime(ret.requested_at)}
							</p>
						</div>

						<a
							href={resolve('/(account)/account/returns/[id]', { id: ret.id })}
							class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
						>
							View Return
						</a>
					</div>
				{/each}
			</div>
		</div>
	{/if}

	{#if order.return_eligible_now && hasAnyRemaining}
		<form
			method="POST"
			action="?/submitReturn"
			enctype="multipart/form-data"
			class="space-y-5 rounded-sm border border-stone bg-ivory p-5"
			{@attach enhance(handleSubmitReturn)}
		>
			<input type="hidden" name="presigned_photo_ids" value={presignedPhotoIds.join(',')} />

			<h3 class="font-serif text-lg text-ink">Request a Return &amp; Refund</h3>

			{#if clientError || formErrorMessage}
				<div
					role="alert"
					class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-xs text-terracotta-deep"
				>
					{clientError ?? formErrorMessage}
				</div>
			{/if}

			{#if uploadStage}
				<div
					role="status"
					class="rounded-sm border border-stone bg-linen px-4 py-2.5 text-xs text-ink"
				>
					{uploadStage}
				</div>
			{/if}

			<div class="space-y-2.5">
				<p class="text-xs tracking-wider text-muted uppercase">Select Defective or Torn Item(s)</p>
				<div class="space-y-2">
					{#each returnableItems as entry (entry.item.id)}
						<div
							class="flex flex-wrap items-center justify-between gap-3 rounded-sm border border-stone bg-linen/30 px-4 py-3 text-xs"
						>
							<div class="space-y-0.5">
								<p class="font-medium text-ink">
									{entry.item.product_title} ({entry.item.color_name}, {entry.item.size_code})
								</p>
								<p class="text-muted">
									SKU: <span class="font-mono">{entry.item.sku}</span> &bull;
									{formatInrFromPaise(entry.item.unit_inclusive_paise)} each &bull;
									{entry.remaining} of {entry.item.quantity} eligible
									{#if entry.item.is_custom_size}
										&bull; Custom tailored (refunded without restock if defective/torn)
									{/if}
								</p>
							</div>

							<div class="flex items-center gap-2">
								<label for={`return-qty-${entry.item.id}`} class="text-muted">Qty:</label>
								<input
									id={`return-qty-${entry.item.id}`}
									name={`return_qty_${entry.item.id}`}
									type="number"
									min="0"
									max={entry.remaining}
									value={entry.remaining > 0 && eligibleSingleCount === 1 ? 1 : 0}
									disabled={entry.remaining === 0 || busy}
									class="min-h-11 w-20 rounded-sm border border-stone bg-ivory px-2 text-sm text-ink"
								/>
							</div>
						</div>
					{/each}
				</div>
			</div>

			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<label
						for="return-reason-category"
						class="block text-xs tracking-wider text-muted uppercase"
					>
						Issue Category
					</label>
					<select
						id="return-reason-category"
						name="reason_category"
						required
						disabled={busy}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
					>
						<option value="defective">Defective / Damaged Craft</option>
						<option value="torn">Torn Fabric or Stitching</option>
					</select>
				</div>

				<div class="space-y-1.5">
					<label for="return-photos" class="block text-xs tracking-wider text-muted uppercase">
						Evidence Photos (1 to {settings.max_photos_per_return}, max 10 MiB each)
					</label>
					<input
						bind:this={fileInputEl}
						id="return-photos"
						name="photos"
						type="file"
						accept="image/jpeg,image/png,image/webp"
						multiple
						disabled={busy}
						onchange={handleFileChange}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 py-2 text-xs text-ink file:mr-3 file:rounded-sm file:border-0 file:bg-linen file:px-3 file:py-1.5 file:text-xs file:font-medium file:text-ink"
					/>
					<p class="text-[11px] text-muted">
						JPEG, PNG, or WebP. Photos are kept strictly private and used only for return review.
					</p>
				</div>
			</div>

			<div class="space-y-1.5">
				<label for="return-customer-note" class="block text-xs tracking-wider text-muted uppercase">
					Describe the Defect or Tear
				</label>
				<textarea
					id="return-customer-note"
					name="customer_note"
					required
					minlength="5"
					maxlength="1000"
					rows="3"
					disabled={busy}
					placeholder="Describe where the garment is torn or defective so our quality team can verify your photos."
					class="w-full rounded-sm border border-stone bg-ivory px-3 py-2.5 text-sm text-ink focus:border-ink focus:outline-none"
				></textarea>
			</div>

			<button
				type="submit"
				disabled={busy}
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep disabled:opacity-60"
			>
				{busy ? 'Submitting Return Request...' : 'Submit Return Request'}
			</button>
		</form>
	{:else if order.return_eligible_now}
		<p class="text-xs text-muted">
			All units in this order are already covered by return requests or refunds.
		</p>
	{/if}
</section>
