export function formatPageTitle(section?: string): string {
	const clean = section?.trim();
	return clean ? `${clean} — Rabistha` : 'Rabistha — Handcrafted Linen, Cotton & Embroidery';
}

export function formatInrFromPaise(paise: number): string {
	const hasFraction = Math.abs(paise % 100) !== 0;
	return new Intl.NumberFormat('en-IN', {
		style: 'currency',
		currency: 'INR',
		minimumFractionDigits: hasFraction ? 2 : 0,
		maximumFractionDigits: hasFraction ? 2 : 0
	}).format(paise / 100);
}

export function formatKolkataDateTime(isoUtc: string | null | undefined): string {
	if (!isoUtc) return '—';
	const date = new Date(isoUtc);
	if (Number.isNaN(date.getTime())) return '—';
	return new Intl.DateTimeFormat('en-IN', {
		timeZone: 'Asia/Kolkata',
		year: 'numeric',
		month: 'short',
		day: '2-digit',
		hour: '2-digit',
		minute: '2-digit',
		hour12: true
	}).format(date);
}

export function serializeSafeJsonLd(payload: Record<string, unknown>): string {
	return JSON.stringify(payload)
		.replace(/</g, '\\u003c')
		.replace(/>/g, '\\u003e')
		.replace(/&/g, '\\u0026')
		.replace(/\u2028/g, '\\u2028')
		.replace(/\u2029/g, '\\u2029');
}

export function buildJsonLdScriptTag(payload: Record<string, unknown>): string {
	return `<script type="application/ld+json">${serializeSafeJsonLd(payload)}</${'script'}>`;
}

export function parseInrInputToPaise(raw: string): number | null {
	const trimmed = raw.trim();
	const match = /^(\d+)(?:\.(\d{1,2}))?$/.exec(trimmed);
	if (!match) return null;

	const whole = Number.parseInt(match[1] ?? '0', 10);
	const fracPadded = (match[2] ?? '').padEnd(2, '0');
	const frac = Number.parseInt(fracPadded, 10);
	const paise = whole * 100 + frac;

	if (!Number.isSafeInteger(paise)) return null;
	return paise;
}
