import { describe, expect, it } from 'vitest';
import { formatWeightKgOrGrams, parseBulkPincodeCsv, readShippingFormState } from './shipping.ts';

describe('shipping utility helpers', () => {
	it('formats grams below 1 kg cleanly and converts >= 1000 g to kg', () => {
		expect(formatWeightKgOrGrams(520)).toBe('520 g');
		expect(formatWeightKgOrGrams(3600)).toBe('3.6 kg');
	});

	it('parses bulk CSV pincode lines with default zone and blocked markers', () => {
		const zones = new Map<string, string>([
			['metro', 'zone-metro-uuid'],
			['remote', 'zone-remote-uuid']
		]);

		const parsed = parseBulkPincodeCsv(
			'# comment\n110001,New Delhi,Delhi,metro\n744301,Campbell Bay,Andaman,remote,blocked,Weather disruption\n302001',
			zones,
			'zone-metro-uuid'
		);
		expect(parsed.ok).toBe(true);
		if (parsed.ok) {
			expect(parsed.entries).toHaveLength(3);
			expect(parsed.entries[1]).toEqual({
				pincode: '744301',
				city: 'Campbell Bay',
				state: 'Andaman',
				zone_id: 'zone-remote-uuid',
				is_serviceable: false,
				blocked_reason: 'Weather disruption'
			});
			expect(parsed.entries[2]?.zone_id).toBe('zone-metro-uuid');
		}

		const bad = parseBulkPincodeCsv('012345', zones, 'zone-metro-uuid');
		expect(bad.ok).toBe(false);
	});

	it('extracts checkShipping form state safely and ignores unrelated actions', () => {
		expect(readShippingFormState(null)).toEqual({
			quote: null,
			errorMessage: null,
			fieldErrors: null,
			enteredPincode: ''
		});

		expect(
			readShippingFormState({
				action: 'addToBag',
				message: 'Out of stock'
			})
		).toEqual({
			quote: null,
			errorMessage: null,
			fieldErrors: null,
			enteredPincode: ''
		});

		const parsed = readShippingFormState({
			action: 'checkShipping',
			pincode: '012345',
			shippingMessage: 'Invalid pincode.',
			shippingFields: { pincode: ['Must be 6 digits starting with 1-9'] }
		});
		expect(parsed.enteredPincode).toBe('012345');
		expect(parsed.errorMessage).toBe('Invalid pincode.');
		expect(parsed.fieldErrors?.pincode).toEqual(['Must be 6 digits starting with 1-9']);
		expect(parsed.quote).toBeNull();
	});
});
