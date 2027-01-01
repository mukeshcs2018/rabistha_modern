import type { ApiSchemas } from '#lib/api/client.ts';

export type TaxPreviewResponse = ApiSchemas['TaxPreviewResponse'];
export type ShippingTaxMode = ApiSchemas['ShippingTaxModeDto'];
export type CustomWorkTaxMode = ApiSchemas['CustomWorkTaxModeDto'];

export interface ActionTaxState {
	taxPreview: TaxPreviewResponse | null;
	taxError: string | null;
}

export function formatGstRatePercent(bps: number): string {
	const pct = bps / 100;
	const clean = Number.isInteger(pct) ? String(pct) : pct.toFixed(2).replace(/\.?0+$/, '');
	return `${clean}%`;
}

export function parsePercentToBps(raw: string): number | null {
	const trimmed = raw.trim();
	const match = /^(\d{1,2})(?:\.(\d{1,2}))?$/.exec(trimmed);
	if (!match) return null;

	const whole = Number.parseInt(match[1] ?? '0', 10);
	const fracPadded = (match[2] ?? '').padEnd(2, '0');
	const frac = Number.parseInt(fracPadded, 10);
	const bps = whole * 100 + frac;
	if (!Number.isSafeInteger(bps) || bps < 0 || bps > 4000) return null;
	return bps;
}

export function toIstDateInputValue(isoUtc: string | null | undefined): string {
	if (!isoUtc) return '';
	const date = new Date(isoUtc);
	if (Number.isNaN(date.getTime())) return '';
	return new Intl.DateTimeFormat('en-CA', {
		timeZone: 'Asia/Kolkata',
		year: 'numeric',
		month: '2-digit',
		day: '2-digit'
	}).format(date);
}

export function istDateInputToIso(raw: string): string | null {
	const trimmed = raw.trim();
	if (!trimmed) return null;
	if (!/^\d{4}-\d{2}-\d{2}$/.test(trimmed)) return null;
	const candidate = `${trimmed}T00:00:00+05:30`;
	return Number.isNaN(new Date(candidate).getTime()) ? null : candidate;
}

export function formatShippingTaxModeLabel(mode: ShippingTaxMode): string {
	switch (mode) {
		case 'exempt':
			return 'Exempt (0%) — Launch ₹0 shipping';
		case 'flat_5':
			return 'Flat 5% GST on shipping';
		case 'flat_18':
			return 'Flat 18% GST on shipping';
		case 'match_highest_garment':
			return 'Match highest garment GST rate';
	}
}

export function formatCustomWorkTaxModeLabel(mode: CustomWorkTaxMode): string {
	switch (mode) {
		case 'included_in_garment':
			return 'Included in garment slab (5% / 18%)';
		case 'separate_18':
			return 'Separate 18% GST on custom surcharge';
	}
}

export function readTaxPreviewFromAction(form: unknown): ActionTaxState {
	if (!form || typeof form !== 'object') {
		return { taxPreview: null, taxError: null };
	}
	const record = form as Record<string, unknown>;
	if (record.action !== 'checkShipping') {
		return { taxPreview: null, taxError: null };
	}
	const taxPreview =
		record.taxPreview && typeof record.taxPreview === 'object'
			? (record.taxPreview as TaxPreviewResponse)
			: null;
	const taxError = typeof record.taxError === 'string' ? record.taxError : null;
	return { taxPreview, taxError };
}
