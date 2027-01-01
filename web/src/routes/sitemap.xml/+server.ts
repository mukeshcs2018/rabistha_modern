import type { RequestHandler } from './$types';
import { createApiClient, type ApiSchemas } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

type PublicProductSummary = ApiSchemas['PublicProductSummaryDto'];

function escapeXml(value: string): string {
	return value
		.replace(/&/g, '&amp;')
		.replace(/</g, '&lt;')
		.replace(/>/g, '&gt;')
		.replace(/"/g, '&quot;')
		.replace(/'/g, '&apos;');
}

export const GET: RequestHandler = async ({ url, fetch }) => {
	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const origin = url.origin;

	const urls: Array<{ loc: string; lastmod?: string }> = [{ loc: `${origin}/` }];

	const catRes = await client.GET('/api/v1/categories');
	if (catRes.response.ok && catRes.data) {
		for (const cat of catRes.data.categories) {
			urls.push({ loc: `${origin}/collections/${encodeURIComponent(cat.slug)}` });
		}
	}

	let cursor: string | undefined;
	for (let page = 0; page < 20; page++) {
		const prodRes = await client.GET('/api/v1/products', {
			params: {
				query: {
					limit: 48,
					sort: 'newest',
					...(cursor ? { cursor } : {})
				}
			}
		});
		if (!prodRes.response.ok || !prodRes.data) break;

		const items: PublicProductSummary[] = prodRes.data.products;
		for (const product of items) {
			urls.push({
				loc: `${origin}/products/${encodeURIComponent(product.slug)}`,
				lastmod: product.published_at
			});
		}

		if (!prodRes.data.next_cursor || items.length === 0) break;
		cursor = prodRes.data.next_cursor;
	}

	const entries = urls
		.map((entry) => {
			const lastmodTag = entry.lastmod ? `<lastmod>${escapeXml(entry.lastmod)}</lastmod>` : '';
			return `<url><loc>${escapeXml(entry.loc)}</loc>${lastmodTag}</url>`;
		})
		.join('');

	const xml = `<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">${entries}</urlset>`;

	return new Response(xml, {
		headers: {
			'content-type': 'application/xml; charset=utf-8',
			'cache-control': 'public, max-age=600'
		}
	});
};
