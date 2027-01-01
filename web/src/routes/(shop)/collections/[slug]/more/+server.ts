import { json } from '@sveltejs/kit';
import type { RequestHandler } from './$types';
import { createApiClient, type ApiSchemas } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

type SizeCode = ApiSchemas['SizeCodeDto'];
type ProductSort = ApiSchemas['ProductSortDto'];

const VALID_SIZES: readonly SizeCode[] = ['XS', 'S', 'M', 'L', 'XL', 'XXL', 'FREE'];

function parseSize(raw: string | null): SizeCode | undefined {
	if (!raw) return undefined;
	const upper = raw.trim().toUpperCase();
	return VALID_SIZES.find((size) => size === upper);
}

function parseSort(raw: string | null): ProductSort {
	if (raw === 'featured' || raw === 'newest' || raw === 'price_asc' || raw === 'price_desc') {
		return raw;
	}
	return 'featured';
}

export const GET: RequestHandler = async ({ params, url, fetch }) => {
	const q = url.searchParams.get('q')?.trim() || undefined;
	const color = url.searchParams.get('color')?.trim() || undefined;
	const size = parseSize(url.searchParams.get('size'));
	const sort = parseSort(url.searchParams.get('sort'));
	const cursor = url.searchParams.get('cursor')?.trim() || undefined;

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const { data, response } = await client.GET('/api/v1/products', {
		params: {
			query: {
				category: params.slug,
				limit: 12,
				sort,
				...(q ? { q } : {}),
				...(color ? { color } : {}),
				...(size ? { size } : {}),
				...(cursor ? { cursor } : {})
			}
		}
	});

	if (!response.ok || !data) {
		return json({ products: [], next_cursor: null }, { status: response.status || 502 });
	}

	return json(
		{
			products: data.products,
			next_cursor: data.next_cursor ?? null
		},
		{
			headers: {
				'cache-control': 'private, no-store'
			}
		}
	);
};
