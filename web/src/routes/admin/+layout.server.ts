import { error, redirect } from '@sveltejs/kit';
import type { LayoutServerLoad } from './$types';
import { fetchCurrentUser } from '#lib/server/auth.ts';

export const load: LayoutServerLoad = async ({ fetch, setHeaders, url }) => {
	setHeaders({ 'cache-control': 'no-store, private' });
	const user = await fetchCurrentUser(fetch);
	if (!user) {
		const target = encodeURIComponent(url.pathname + url.search);
		redirect(303, `/login?next=${target}`);
	}

	if (!user.permissions.includes('admin:dashboard:read')) {
		error(403, 'You do not have permission to access Studio Admin.');
	}

	return { user };
};
