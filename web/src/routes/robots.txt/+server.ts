import type { RequestHandler } from './$types';

export const GET: RequestHandler = ({ url }) => {
	const lines = [
		'User-agent: *',
		'Allow: /',
		'Disallow: /account',
		'Disallow: /login',
		'Disallow: /signup',
		'Disallow: /admin',
		'Disallow: /checkout',
		'Disallow: /api/',
		`Sitemap: ${url.origin}/sitemap.xml`
	];

	return new Response(`${lines.join('\n')}\n`, {
		headers: {
			'content-type': 'text/plain; charset=utf-8',
			'cache-control': 'public, max-age=3600'
		}
	});
};
