import { describe, expect, it } from 'vitest';
import {
	buildJsonLdScriptTag,
	formatInrFromPaise,
	formatKolkataDateTime,
	formatPageTitle,
	parseInrInputToPaise,
	serializeSafeJsonLd
} from './format';

describe('format helpers', () => {
	it('builds storefront page titles cleanly', () => {
		expect(formatPageTitle()).toBe('Rabistha — Handcrafted Linen, Cotton & Embroidery');
		expect(formatPageTitle('My Account')).toBe('My Account — Rabistha');
	});

	it('formats paise into Indian Rupee amounts cleanly', () => {
		expect(formatInrFromPaise(380000)).toContain('3,800');
		expect(formatInrFromPaise(125050)).toContain('1,250.50');
	});

	it('parses decimal INR strings into exact integer paise without floats', () => {
		expect(parseInrInputToPaise('3800')).toBe(380000);
		expect(parseInrInputToPaise('2625.01')).toBe(262501);
		expect(parseInrInputToPaise('2950.5')).toBe(295050);
		expect(parseInrInputToPaise('12.345')).toBeNull();
		expect(parseInrInputToPaise('-100')).toBeNull();
		expect(parseInrInputToPaise('abc')).toBeNull();
	});

	it('formats UTC timestamps in Asia/Kolkata and handles invalid inputs', () => {
		expect(formatKolkataDateTime('2026-12-30T12:00:00Z')).toContain('5:30');
		expect(formatKolkataDateTime(null)).toBe('—');
		expect(formatKolkataDateTime('not-a-date')).toBe('—');
	});

	it('escapes HTML-sensitive characters in serialized JSON-LD and script tags', () => {
		const raw = serializeSafeJsonLd({ name: '</script><script>alert(1)</script>' });
		expect(raw).not.toContain('</script>');
		expect(raw).toContain('\\u003c/script\\u003e');

		const tag = buildJsonLdScriptTag({ name: 'Co-ord Set </script>' });
		expect(tag.startsWith('<script type="application/ld+json">')).toBe(true);
		expect(tag.endsWith('</script>')).toBe(true);
		expect(tag.slice(35, -9)).not.toContain('</script>');
	});
});
