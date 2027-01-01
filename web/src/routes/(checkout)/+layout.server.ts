import { redirect } from '@sveltejs/kit';
import type { LayoutServerLoad } from './$types';
import { fetchCurrentUser } from '#lib/server/auth.ts';

export const load: LayoutServerLoad = async ({ fetch, setHeaders }) => {
	setHeaders({ 'cache-control': 'no-store, private' });
	const user = await fetchCurrentUser(fetch);
	if (!user) {
		redirect(303, '/login?next=/checkout');
	}
	return { user };
};
