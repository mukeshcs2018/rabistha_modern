import type { Cookies } from '@sveltejs/kit';
import { describe, expect, it } from 'vitest';
import {
	forwardAuthCookiesFromResponse,
	parseSetCookieHeader,
	resolveTurnstileToken,
	sanitizeRedirectPath
} from './auth';

describe('server auth cookie and verification helpers', () => {
	it('parses __Host- session cookie attributes safely', () => {
		const parsed = parseSetCookieHeader(
			'__Host-rabistha_session=abc123token; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=2592000'
		);
		expect(parsed).toEqual({
			name: '__Host-rabistha_session',
			value: 'abc123token',
			path: '/',
			httpOnly: true,
			secure: true,
			sameSite: 'lax',
			maxAge: 2592000
		});
	});

	it('forwards Set-Cookie set and clear directives to SvelteKit cookies', () => {
		const setCalls: Array<{ name: string; value: string; opts: unknown }> = [];
		const deleteCalls: Array<{ name: string; opts: unknown }> = [];

		const mockCookies = {
			set(name: string, value: string, opts: unknown) {
				setCalls.push({ name, value, opts });
			},
			delete(name: string, opts: unknown) {
				deleteCalls.push({ name, opts });
			}
		} as unknown as Cookies;

		const loginHeaders = new Headers();
		loginHeaders.append(
			'set-cookie',
			'rabistha_session=secret_tok; Path=/; HttpOnly; SameSite=Lax; Max-Age=3600'
		);
		forwardAuthCookiesFromResponse(new Response(null, { headers: loginHeaders }), mockCookies);

		expect(setCalls).toEqual([
			{
				name: 'rabistha_session',
				value: 'secret_tok',
				opts: {
					path: '/',
					httpOnly: true,
					secure: false,
					sameSite: 'lax',
					maxAge: 3600
				}
			}
		]);

		const logoutHeaders = new Headers();
		logoutHeaders.append(
			'set-cookie',
			'rabistha_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0'
		);
		forwardAuthCookiesFromResponse(new Response(null, { headers: logoutHeaders }), mockCookies);

		expect(deleteCalls).toEqual([
			{
				name: 'rabistha_session',
				opts: {
					path: '/',
					httpOnly: true,
					secure: false,
					sameSite: 'lax'
				}
			}
		]);
	});

	it('requires a browser Turnstile token only when site key is configured', () => {
		expect(resolveTurnstileToken('', undefined)).toEqual({
			ok: true,
			token: 'dev-bypass-token'
		});
		expect(resolveTurnstileToken('', '1x00000000000000000000AA')).toEqual({
			ok: false,
			message: 'Please complete the human verification challenge.'
		});
		expect(resolveTurnstileToken('cf-token-xyz', '1x00000000000000000000AA')).toEqual({
			ok: true,
			token: 'cf-token-xyz'
		});
	});

	it('rejects protocol-relative or external redirect targets', () => {
		expect(sanitizeRedirectPath('/account')).toBe('/account');
		expect(sanitizeRedirectPath('https://evil.example')).toBe('/account');
		expect(sanitizeRedirectPath('//evil.example')).toBe('/account');
		expect(sanitizeRedirectPath('/\\evil.example')).toBe('/account');
	});
});
