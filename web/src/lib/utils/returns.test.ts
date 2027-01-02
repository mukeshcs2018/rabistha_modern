import { describe, expect, it } from 'vitest';
import {
	MAX_RETURN_PHOTO_BYTES,
	formatReturnReasonLabel,
	formatReturnStatusLabel,
	isAllowedReturnPhotoType,
	isReturnWindowOpen,
	sumReturnItemsPaise,
	validateReturnPhotoFiles
} from './returns.ts';

function fakeFile(name: string, type: string, size: number): File {
	return {
		name,
		type,
		size
	} as unknown as File;
}

describe('returns helpers', () => {
	it('formats return statuses and reasons clearly', () => {
		expect(formatReturnStatusLabel('requested')).toBe('Under Review');
		expect(formatReturnStatusLabel('approved')).toBe('Approved — Refund Initiated');
		expect(formatReturnStatusLabel('completed')).toBe('Completed & Refunded');
		expect(formatReturnStatusLabel('rejected')).toBe('Rejected');

		expect(formatReturnReasonLabel('defective')).toBe('Defective / Damaged Craft');
		expect(formatReturnReasonLabel('torn')).toBe('Torn Fabric or Stitching');
	});

	it('validates allowed image MIME types, counts, and 10 MiB limit', () => {
		expect(isAllowedReturnPhotoType('image/jpeg')).toBe(true);
		expect(isAllowedReturnPhotoType('IMAGE/WEBP')).toBe(true);
		expect(isAllowedReturnPhotoType('image/svg+xml')).toBe(false);

		expect(validateReturnPhotoFiles([], 5)).toContain('at least 1 evidence photo');
		expect(
			validateReturnPhotoFiles(
				Array.from({ length: 6 }, (_, i) => fakeFile(`p${i}.webp`, 'image/webp', 1024)),
				5
			)
		).toContain('at most 5');
		expect(validateReturnPhotoFiles([fakeFile('bad.svg', 'image/svg+xml', 1024)], 5)).toContain(
			'JPEG, PNG, or WebP'
		);
		expect(
			validateReturnPhotoFiles([fakeFile('huge.jpg', 'image/jpeg', MAX_RETURN_PHOTO_BYTES + 1)], 5)
		).toContain('10 MiB');
		expect(validateReturnPhotoFiles([fakeFile('ok.png', 'image/png', 4096)], 5)).toBeNull();
	});

	it('sums line totals and evaluates return deadline', () => {
		expect(sumReturnItemsPaise([{ line_total_paise: 120_000 }, { line_total_paise: 55_000 }])).toBe(
			175_000
		);

		const now = Date.UTC(2027, 0, 5, 10, 0, 0);
		expect(isReturnWindowOpen(new Date(now + 60_000).toISOString(), now)).toBe(true);
		expect(isReturnWindowOpen(new Date(now - 1_000).toISOString(), now)).toBe(false);
		expect(isReturnWindowOpen(null, now)).toBe(false);
	});
});
