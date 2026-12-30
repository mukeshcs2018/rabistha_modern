import { describe, expect, it } from 'vitest';
import { formatPageTitle } from './format';

describe('formatPageTitle', () => {
	it('returns default brand title when section is omitted or blank', () => {
		expect(formatPageTitle()).toBe('Rabistha — Handcrafted Linen, Cotton & Embroidery');
		expect(formatPageTitle('   ')).toBe('Rabistha — Handcrafted Linen, Cotton & Embroidery');
	});

	it('formats section title with brand suffix', () => {
		expect(formatPageTitle('Co-ord Sets')).toBe('Co-ord Sets — Rabistha');
	});
});
