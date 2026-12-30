export function formatPageTitle(section?: string): string {
	const clean = section?.trim();
	return clean ? `${clean} — Rabistha` : 'Rabistha — Handcrafted Linen, Cotton & Embroidery';
}
