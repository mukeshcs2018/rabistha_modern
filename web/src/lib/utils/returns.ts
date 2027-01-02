export const MAX_RETURN_PHOTO_BYTES = 10 * 1024 * 1024;

export const ALLOWED_RETURN_PHOTO_MIME_TYPES = ['image/jpeg', 'image/png', 'image/webp'] as const;

export type ReturnReasonCategory = 'defective' | 'torn';

export function formatReturnStatusLabel(status: string): string {
	switch (status) {
		case 'requested':
			return 'Under Review';
		case 'approved':
			return 'Approved — Refund Initiated';
		case 'completed':
			return 'Completed & Refunded';
		case 'rejected':
			return 'Rejected';
		default:
			return status;
	}
}

export function formatReturnReasonLabel(reason: string): string {
	switch (reason) {
		case 'defective':
			return 'Defective / Damaged Craft';
		case 'torn':
			return 'Torn Fabric or Stitching';
		default:
			return reason;
	}
}

export function isAllowedReturnPhotoType(mimeType: string): boolean {
	const normalized = mimeType.trim().toLowerCase();
	return (ALLOWED_RETURN_PHOTO_MIME_TYPES as readonly string[]).includes(normalized);
}

export function validateReturnPhotoFiles(files: readonly File[], maxCount: number): string | null {
	if (files.length === 0) {
		return 'Upload at least 1 evidence photo (JPEG, PNG, or WebP).';
	}
	if (files.length > maxCount) {
		return `You can attach at most ${maxCount} evidence photos per return request.`;
	}

	for (const file of files) {
		if (file.size <= 0) {
			return `Selected file "${file.name || 'photo'}" is empty.`;
		}
		if (file.size > MAX_RETURN_PHOTO_BYTES) {
			return `Photo "${file.name || 'photo'}" exceeds the 10 MiB limit.`;
		}
		if (file.type && !isAllowedReturnPhotoType(file.type)) {
			return `Photo "${file.name || 'photo'}" must be JPEG, PNG, or WebP.`;
		}
	}

	return null;
}

export function sumReturnItemsPaise(items: ReadonlyArray<{ line_total_paise: number }>): number {
	return items.reduce((sum, item) => sum + item.line_total_paise, 0);
}

export function isReturnWindowOpen(
	eligibleUntilIso: string | null | undefined,
	nowMs = Date.now()
): boolean {
	if (!eligibleUntilIso) return false;
	const deadlineMs = new Date(eligibleUntilIso).getTime();
	if (Number.isNaN(deadlineMs)) return false;
	return nowMs <= deadlineMs;
}
