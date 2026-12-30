export function formatPageTitle(section?: string): string {
	const clean = section?.trim();
	return clean ? `${clean} — Rabistha` : 'Rabistha — Handcrafted Linen, Cotton & Embroidery';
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
