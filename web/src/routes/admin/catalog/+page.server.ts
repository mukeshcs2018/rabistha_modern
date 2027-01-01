import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { createApiClient, extractApiError, type ApiSchemas } from '#lib/api/client.ts';
import { readFormString } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

type ProductStatus = ApiSchemas['ProductStatusDto'];

function parseStatus(raw: string | null | undefined): ProductStatus | undefined {
	if (raw === 'draft' || raw === 'published' || raw === 'archived') {
		return raw;
	}
	return undefined;
}

export const load: PageServerLoad = async ({ parent, fetch, url }) => {
	const { user } = await parent();
	const cursor = url.searchParams.get('cursor')?.trim() || undefined;
	const status = parseStatus(url.searchParams.get('status'));
	const categoryId = url.searchParams.get('category_id')?.trim() || undefined;
	const q = url.searchParams.get('q')?.trim() || undefined;

	if (!user.permissions.includes('catalog:read')) {
		return {
			user,
			allowed: false,
			categories: [],
			products: [],
			nextCursor: null,
			filters: {
				status: status ?? '',
				categoryId: categoryId ?? '',
				q: q ?? ''
			},
			loadError: null
		};
	}

	const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
	const [catRes, prodRes] = await Promise.all([
		client.GET('/api/v1/admin/categories'),
		client.GET('/api/v1/admin/products', {
			params: {
				query: {
					limit: 20,
					...(cursor ? { cursor } : {}),
					...(status ? { status } : {}),
					...(categoryId ? { category_id: categoryId } : {}),
					...(q ? { q } : {})
				}
			}
		})
	]);

	if (!catRes.response.ok || !prodRes.response.ok || !prodRes.data) {
		const parsed = extractApiError(
			prodRes.error ?? catRes.error,
			'Unable to load catalog records.'
		);
		return {
			user,
			allowed: true,
			categories: catRes.data?.categories ?? [],
			products: [],
			nextCursor: null,
			filters: {
				status: status ?? '',
				categoryId: categoryId ?? '',
				q: q ?? ''
			},
			loadError: parsed.message
		};
	}

	return {
		user,
		allowed: true,
		categories: catRes.data?.categories ?? [],
		products: prodRes.data.products,
		nextCursor: prodRes.data.next_cursor ?? null,
		filters: {
			status: status ?? '',
			categoryId: categoryId ?? '',
			q: q ?? ''
		},
		loadError: null
	};
};

export const actions: Actions = {
	createProduct: async ({ request, fetch }) => {
		const formData = await request.formData();
		const category_id = readFormString(formData, 'category_id');
		const title = readFormString(formData, 'title');
		const slug = readFormString(formData, 'slug');
		const subtitle = readFormString(formData, 'subtitle');
		const fabric = readFormString(formData, 'fabric');
		const allow_custom_size = formData.get('allow_custom_size') === 'on';

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { data, error, response } = await client.POST('/api/v1/admin/products', {
			body: {
				category_id,
				title,
				slug,
				...(subtitle ? { subtitle } : {}),
				...(fabric ? { fabric } : {}),
				allow_custom_size
			}
		});

		if (!response.ok || !data) {
			const parsed = extractApiError(error, 'Unable to create product draft.');
			return fail(response.status || 400, {
				formType: 'createProduct',
				message: parsed.message,
				fields: parsed.fields
			});
		}

		redirect(303, `/admin/catalog/${data.product.id}`);
	},

	createCategory: async ({ request, fetch }) => {
		const formData = await request.formData();
		const name = readFormString(formData, 'name');
		const slug = readFormString(formData, 'slug');
		const description = readFormString(formData, 'description');
		const sortRaw = readFormString(formData, 'sort_order');
		const sort_order = sortRaw ? Number.parseInt(sortRaw, 10) : 0;

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.POST('/api/v1/admin/categories', {
			body: {
				name,
				slug,
				description,
				sort_order: Number.isFinite(sort_order) ? sort_order : 0,
				is_active: true
			}
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to create category.');
			return fail(response.status || 400, {
				formType: 'category',
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return { successMessage: `Collection "${name}" created.` };
	},

	toggleCategory: async ({ request, fetch }) => {
		const formData = await request.formData();
		const id = readFormString(formData, 'category_id');
		const nextActive = readFormString(formData, 'next_active') === 'true';

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const { error, response } = await client.PATCH('/api/v1/admin/categories/{id}', {
			params: { path: { id } },
			body: { is_active: nextActive }
		});

		if (!response.ok) {
			const parsed = extractApiError(error, 'Unable to update collection status.');
			return fail(response.status || 400, {
				formType: 'category',
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			successMessage: nextActive ? 'Collection activated on storefront.' : 'Collection hidden.'
		};
	}
};
