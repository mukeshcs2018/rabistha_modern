import { error } from '@sveltejs/kit';
import type { PageServerLoad } from './$types';
import { createApiClient, extractApiError, type ApiSchemas } from '#lib/api/client.ts';
import { getServerEnv } from '#lib/server/env.ts';

type SizeCode = ApiSchemas['SizeCodeDto'];
type ProductSort = ApiSchemas['ProductSortDto'];

const VALID_SIZES: readonly SizeCode[] = ['XS', 'S', 'M', 'L', 'XL', 'XXL', 'FREE'];

function parseSize(raw: string | null | undefined): SizeCode | undefined {
	if (!raw) return undefined;
	const upper = raw.trim().toUpperCase();
	return VALID_SIZES.find((size) => size === upper);
}

function parseSort(raw: string | null | undefined): ProductSort {
	if (raw === 'featured' || raw === 'newest' || raw === 'price_asc' || raw === 'price_desc') {
		return raw;
	}
	return 'featured';
}

export const load: PageServerLoad = async ({ parent, params, url, fetch }) => {
	const { categories } = await parent();
	const category = categories.find((cat) => cat.slug === params.slug);
	if (!category) {
		error(404, 'Collection not found.');
	}

	const q = url.searchParams.get('q')?.trim() || undefined;
	const color = url.searchParams.get('color')?.trim() || undefined;
	const size = parseSize(url.searchParams.get('size'));
	const sort = parseSort(url.searchParams.get('sort'));
	const cursor = url.searchParams.get('cursor')?.trim() || undefined;

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const {
		data,
		error: apiError,
		response
	} = await client.GET('/api/v1/products', {
		params: {
			query: {
				category: category.slug,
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
		const parsed = extractApiError(apiError, 'Unable to load collection products.');
		return {
			category,
			products: [],
			nextCursor: null,
			filters: {
				q: q ?? '',
				color: color ?? '',
				size: size ?? '',
				sort
			},
			filterKey: `${category.slug}:${q ?? ''}:${color ?? ''}:${size ?? ''}:${sort}:${cursor ?? ''}`,
			canonicalUrl: `${url.origin}/collections/${category.slug}`,
			loadError: parsed.message
		};
	}

	return {
		category,
		products: data.products,
		nextCursor: data.next_cursor ?? null,
		filters: {
			q: q ?? '',
			color: color ?? '',
			size: size ?? '',
			sort
		},
		filterKey: `${category.slug}:${q ?? ''}:${color ?? ''}:${size ?? ''}:${sort}:${cursor ?? ''}`,
		canonicalUrl: `${url.origin}/collections/${category.slug}`,
		loadError: null
	};
};
