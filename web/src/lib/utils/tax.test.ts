import { describe, expect, it } from 'vitest';
import {
	formatCustomWorkTaxModeLabel,
	formatGstRatePercent,
	formatShippingTaxModeLabel,
	istDateInputToIso,
	parsePercentToBps,
	readTaxPreviewFromAction,
	toIstDateInputValue
} from './tax.ts';

describe('tax utility helpers', () => {
	it('formats basis points as clean GST percentages and parses percent inputs', () => {
		expect(formatGstRatePercent(500)).toBe('5%');
		expect(formatGstRatePercent(1800)).toBe('18%');
		expect(formatGstRatePercent(250)).toBe('2.5%');

		expect(parsePercentToBps('5')).toBe(500);
		expect(parsePercentToBps('18')).toBe(1800);
		expect(parsePercentToBps('2.5')).toBe(250);
		expect(parsePercentToBps('45')).toBeNull();
		expect(parsePercentToBps('abc')).toBeNull();
	});

	it('converts IST dates cleanly between RFC3339 and YYYY-MM-DD', () => {
		expect(toIstDateInputValue('2025-12-31T18:30:00Z')).toBe('2026-01-01');
		expect(toIstDateInputValue(null)).toBe('');
		expect(istDateInputToIso('2026-01-01')).toBe('2026-01-01T00:00:00+05:30');
		expect(istDateInputToIso('invalid')).toBeNull();
	});

	it('provides readable labels and safely extracts action tax state', () => {
		expect(formatShippingTaxModeLabel('exempt')).toContain('Exempt');
		expect(formatCustomWorkTaxModeLabel('included_in_garment')).toContain('garment slab');

		expect(readTaxPreviewFromAction(null)).toEqual({ taxPreview: null, taxError: null });
		expect(readTaxPreviewFromAction({ action: 'clearCart' })).toEqual({
			taxPreview: null,
			taxError: null
		});
		expect(
			readTaxPreviewFromAction({
				action: 'checkShipping',
				taxError: 'Ambiguous GST band'
			})
		).toEqual({
			taxPreview: null,
			taxError: 'Ambiguous GST band'
		});
	});
});
