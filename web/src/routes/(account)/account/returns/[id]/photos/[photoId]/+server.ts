import type { RequestHandler } from './$types';
import { proxyPrivateReturnPhoto } from '#lib/server/returns.ts';

export const GET: RequestHandler = async ({ params, fetch }) => {
	return proxyPrivateReturnPhoto(fetch, params.id, params.photoId);
};
