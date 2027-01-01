import type { ApiSchemas } from '#lib/api/client.ts';

export type CustomMeasurements = ApiSchemas['CustomMeasurementsDto'];
export type PublicVariant = ApiSchemas['PublicVariantDto'];

export const XL_CUTOFF_INCHES = {
	bust_in: 42,
	waist_in: 36,
	hip_in: 45
} as const;

export const CUSTOM_LEAD_TIME_DAYS = {
	min: 5,
	max: 7
} as const;

export interface MeasurementFieldSpec {
	key: keyof CustomMeasurements;
	label: string;
	shortLabel: string;
	min: number;
	max: number;
	placeholder: string;
	hint: string;
}

export const MEASUREMENT_FIELDS: readonly MeasurementFieldSpec[] = [
	{
		key: 'bust_in',
		label: 'Bust (inches)',
		shortLabel: 'Bust',
		min: 24,
		max: 66,
		placeholder: '36.5',
		hint: 'Around the fullest part of your bust (XL up to 42")'
	},
	{
		key: 'waist_in',
		label: 'Waist (inches)',
		shortLabel: 'Waist',
		min: 20,
		max: 62,
		placeholder: '30',
		hint: 'Around your natural waistline (XL up to 36")'
	},
	{
		key: 'hip_in',
		label: 'Hip (inches)',
		shortLabel: 'Hip',
		min: 26,
		max: 70,
		placeholder: '39',
		hint: 'Around the fullest part of your hips (XL up to 45")'
	},
	{
		key: 'shoulder_in',
		label: 'Shoulder (inches)',
		shortLabel: 'Shoulder',
		min: 11,
		max: 24,
		placeholder: '14.5',
		hint: 'From shoulder seam to shoulder seam across the upper back'
	},
	{
		key: 'sleeve_length_in',
		label: 'Sleeve length (inches)',
		shortLabel: 'Sleeve',
		min: 3,
		max: 30,
		placeholder: '16.5',
		hint: 'From shoulder tip down along the arm to desired cuff'
	},
	{
		key: 'top_length_in',
		label: 'Top / Kurta length (inches)',
		shortLabel: 'Top length',
		min: 12,
		max: 65,
		placeholder: '41',
		hint: 'From highest shoulder point down to desired hem'
	},
	{
		key: 'bottom_length_in',
		label: 'Bottom length (inches)',
		shortLabel: 'Bottom length',
		min: 14,
		max: 55,
		placeholder: '38.5',
		hint: 'From natural waist down to ankle/hem'
	}
] as const;

export const STANDARD_SIZE_CHART_INCHES = [
	{ size: 'XS', bust: '34', waist: '26', hip: '36', shoulder: '13.5' },
	{ size: 'S', bust: '36', waist: '28', hip: '38', shoulder: '14' },
	{ size: 'M', bust: '38', waist: '30', hip: '40', shoulder: '14.5' },
	{ size: 'L', bust: '40', waist: '33', hip: '42', shoulder: '15' },
	{ size: 'XL', bust: '42', waist: '36', hip: '45', shoulder: '15.5' },
	{ size: 'XXL (+15%)', bust: '44', waist: '38', hip: '47', shoulder: '16' }
] as const;

export function isAboveXlMeasurements(
	m: Pick<CustomMeasurements, 'bust_in' | 'waist_in' | 'hip_in'>
): boolean {
	return (
		m.bust_in > XL_CUTOFF_INCHES.bust_in ||
		m.waist_in > XL_CUTOFF_INCHES.waist_in ||
		m.hip_in > XL_CUTOFF_INCHES.hip_in
	);
}

export function computeCustomUnitPricePaise(
	basePricePaise: number,
	m: Pick<CustomMeasurements, 'bust_in' | 'waist_in' | 'hip_in'>
): { isAboveXl: boolean; surchargePaise: number; unitPricePaise: number } {
	const aboveXl = isAboveXlMeasurements(m);
	const surchargePaise = aboveXl ? Math.floor((basePricePaise * 15 + 50) / 100) : 0;
	return {
		isAboveXl: aboveXl,
		surchargePaise,
		unitPricePaise: basePricePaise + surchargePaise
	};
}

export function findCustomBasePricePaise(colorVariants: readonly PublicVariant[]): number | null {
	const baseSizes = new Set(['XS', 'S', 'M', 'L', 'XL', 'FREE']);
	const sxl = colorVariants.filter((v) => baseSizes.has(v.size_code));
	const pool = sxl.length > 0 ? sxl : colorVariants;
	const first = pool[0];
	if (!first) return null;
	return pool.reduce((min, v) => (v.price_paise < min ? v.price_paise : min), first.price_paise);
}

export function parseMeasurementsFormData(
	data: FormData
):
	| { ok: true; measurements: CustomMeasurements }
	| { ok: false; message: string; fields: Record<string, string[]> } {
	const fields: Record<string, string[]> = {};
	const values: Partial<CustomMeasurements> = {};

	for (const spec of MEASUREMENT_FIELDS) {
		const rawEntry = data.get(spec.key);
		const raw = typeof rawEntry === 'string' ? rawEntry.trim() : '';
		const parsed = Number(raw);
		if (!raw || !Number.isFinite(parsed) || parsed < spec.min || parsed > spec.max) {
			fields[`measurements.${spec.key}`] = [
				`Enter a valid number between ${spec.min} and ${spec.max} inches.`
			];
			continue;
		}
		values[spec.key] = Math.round(parsed * 100) / 100;
	}

	if (Object.keys(fields).length > 0) {
		return {
			ok: false,
			message: 'Please enter all 7 garment measurements within valid inch ranges.',
			fields
		};
	}

	return {
		ok: true,
		measurements: values as CustomMeasurements
	};
}
