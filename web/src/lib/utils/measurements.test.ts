import { describe, expect, it } from 'vitest';
import {
	computeCustomUnitPricePaise,
	findCustomBasePricePaise,
	isAboveXlMeasurements,
	parseMeasurementsFormData,
	type PublicVariant
} from './measurements.ts';

describe('custom size measurements and pricing helpers', () => {
	it('keeps base S-XL price at +0% up to 42/36/45 and adds +15% above XL', () => {
		expect(isAboveXlMeasurements({ bust_in: 42, waist_in: 36, hip_in: 45 })).toBe(false);
		expect(computeCustomUnitPricePaise(399_000, { bust_in: 42, waist_in: 36, hip_in: 45 })).toEqual(
			{
				isAboveXl: false,
				surchargePaise: 0,
				unitPricePaise: 399_000
			}
		);

		expect(computeCustomUnitPricePaise(400_000, { bust_in: 43, waist_in: 35, hip_in: 44 })).toEqual(
			{
				isAboveXl: true,
				surchargePaise: 60_000,
				unitPricePaise: 460_000
			}
		);
		expect(computeCustomUnitPricePaise(399_900, { bust_in: 40, waist_in: 37, hip_in: 44 })).toEqual(
			{
				isAboveXl: true,
				surchargePaise: 59_985,
				unitPricePaise: 459_885
			}
		);
	});

	it('resolves S-XL base price across colourway variants even when XXL is higher', () => {
		const variants: PublicVariant[] = [
			{
				id: '1',
				sku: 'A-S',
				color_name: 'Ivory',
				color_hex: '#FAF8F5',
				size_code: 'S',
				price_paise: 399_000,
				mrp_paise: 499_000,
				compare_at_price_paise: null,
				available_qty: 2,
				in_stock: true,
				weight_grams: 500,
				length_cm: null,
				width_cm: null,
				height_cm: null,
				sort_order: 1
			},
			{
				id: '2',
				sku: 'A-XXL',
				color_name: 'Ivory',
				color_hex: '#FAF8F5',
				size_code: 'XXL',
				price_paise: 458_900,
				mrp_paise: 499_000,
				compare_at_price_paise: null,
				available_qty: 0,
				in_stock: false,
				weight_grams: 540,
				length_cm: null,
				width_cm: null,
				height_cm: null,
				sort_order: 2
			}
		];
		expect(findCustomBasePricePaise(variants)).toBe(399_000);
	});

	it('validates all 7 required inch measurements from FormData', () => {
		const valid = new FormData();
		valid.set('bust_in', '38.5');
		valid.set('waist_in', '31');
		valid.set('hip_in', '40.25');
		valid.set('shoulder_in', '14.5');
		valid.set('sleeve_length_in', '16');
		valid.set('top_length_in', '41');
		valid.set('bottom_length_in', '38');

		const res = parseMeasurementsFormData(valid);
		expect(res.ok).toBe(true);
		if (res.ok) {
			expect(res.measurements.hip_in).toBe(40.25);
		}

		const bad = new FormData();
		bad.set('bust_in', '10');
		const err = parseMeasurementsFormData(bad);
		expect(err.ok).toBe(false);
		if (!err.ok) {
			expect(err.fields['measurements.bust_in']).toBeDefined();
			expect(err.fields['measurements.bottom_length_in']).toBeDefined();
		}
	});
});
