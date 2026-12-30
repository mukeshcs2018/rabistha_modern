import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { PUBLIC_TURNSTILE_SITE_KEY } from '$app/env/public';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import { forwardAuthCookiesFromResponse, resolveTurnstileToken } from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

function formString(data: FormData, key: string): string {
	const value = data.get(key);
	return typeof value === 'string' ? value.trim() : '';
}

function rawFormString(data: FormData, key: string): string {
	const value = data.get(key);
	return typeof value === 'string' ? value : '';
}

export const load: PageServerLoad = async ({ parent }) => {
	const { user } = await parent();
	if (user) {
		redirect(303, '/account');
	}
	return {};
};

export const actions: Actions = {
	requestOtp: async ({ request, fetch }) => {
		const data = await request.formData();
		const email = formString(data, 'email');
		const fullName = formString(data, 'full_name');
		const turnstile = resolveTurnstileToken(data.get('turnstile_token'), PUBLIC_TURNSTILE_SITE_KEY);
		if (!turnstile.ok) {
			return fail(400, {
				step: 'request' as const,
				email,
				fullName,
				message: turnstile.message,
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: okData,
			error,
			response
		} = await client.POST('/api/v1/auth/otp/request', {
			body: {
				email,
				purpose: 'signup',
				turnstile_token: turnstile.token
			}
		});

		if (!response.ok || !okData) {
			const parsed = extractApiError(error, 'Unable to send verification code.');
			return fail(response.status || 400, {
				step: 'request' as const,
				email,
				fullName,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			step: 'verify' as const,
			email,
			fullName,
			successMessage: okData.message
		};
	},

	signup: async ({ request, fetch, cookies }) => {
		const data = await request.formData();
		const email = formString(data, 'email');
		const fullName = formString(data, 'full_name');
		const password = rawFormString(data, 'password');
		const otpCode = formString(data, 'otp_code');
		const turnstile = resolveTurnstileToken(data.get('turnstile_token'), PUBLIC_TURNSTILE_SITE_KEY);
		if (!turnstile.ok) {
			return fail(400, {
				step: 'verify' as const,
				email,
				fullName,
				message: turnstile.message,
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: authData,
			error,
			response
		} = await client.POST('/api/v1/auth/signup', {
			body: {
				email,
				full_name: fullName,
				password,
				otp_code: otpCode,
				turnstile_token: turnstile.token,
				client_type: 'web'
			}
		});

		if (!response.ok || !authData) {
			const parsed = extractApiError(error, 'Unable to complete registration.');
			return fail(response.status || 400, {
				step: 'verify' as const,
				email,
				fullName,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		forwardAuthCookiesFromResponse(response, cookies);
		redirect(303, '/account');
	}
};
