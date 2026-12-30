import type { LayoutServerLoad } from './$types';
import { PUBLIC_TURNSTILE_SITE_KEY } from '$app/env/public';
import { fetchCurrentUser } from '#lib/server/auth.ts';

export const load: LayoutServerLoad = async ({ fetch, setHeaders }) => {
	setHeaders({ 'cache-control': 'no-store, private' });
	const user = await fetchCurrentUser(fetch);
	return {
		user,
		turnstileSiteKey: PUBLIC_TURNSTILE_SITE_KEY ?? null
	};
};
