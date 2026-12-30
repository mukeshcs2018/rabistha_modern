import { describe, expect, it } from 'vitest';
import { formatKolkataDateTime, formatPageTitle } from './format';

describe('format helpers', () => {
	it('builds storefront page titles cleanly', () => {
		expect(formatPageTitle()).toBe('Rabistha — Handcrafted Linen, Cotton & Embroidery');
		expect(formatPageTitle('My Account')).toBe('My Account — Rabistha');
	});

	it('formats UTC timestamps in Asia/Kolkata and handles invalid inputs', () => {
		expect(formatKolkataDateTime('2026-12-30T12:00:00Z')).toContain('5:30');
		expect(formatKolkataDateTime(null)).toBe('—');
		expect(formatKolkataDateTime('not-a-date')).toBe('—');
	});
});
