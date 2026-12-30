import { fail, redirect } from '@sveltejs/kit';
import type { Actions, PageServerLoad } from './$types';
import { PUBLIC_TURNSTILE_SITE_KEY } from '$app/env/public';
import { createApiClient, extractApiError } from '#lib/api/client.ts';
import {
	forwardAuthCookiesFromResponse,
	resolveTurnstileToken,
	sanitizeRedirectPath
} from '#lib/server/auth.ts';
import { getServerEnv } from '#lib/server/env.ts';

function formString(data: FormData, key: string): string {
	const value = data.get(key);
	return typeof value === 'string' ? value.trim() : '';
}

function rawFormString(data: FormData, key: string): string {
	const value = data.get(key);
	return typeof value === 'string' ? value : '';
}

export const load: PageServerLoad = async ({ parent, url }) => {
	const { user } = await parent();
	if (user) {
		redirect(303, sanitizeRedirectPath(url.searchParams.get('next')));
	}
	return {};
};

export const actions: Actions = {
	loginPassword: async ({ request, fetch, cookies, url }) => {
		const data = await request.formData();
		const email = formString(data, 'email');
		const password = rawFormString(data, 'password');
		const totpRaw = formString(data, 'totp_code');

		const turnstile = resolveTurnstileToken(data.get('turnstile_token'), PUBLIC_TURNSTILE_SITE_KEY);
		if (!turnstile.ok) {
			return fail(400, {
				mode: 'password',
				email,
				message: turnstile.message,
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: authData,
			error,
			response
		} = await client.POST('/api/v1/auth/login', {
			body: {
				email,
				password,
				client_type: 'web',
				turnstile_token: turnstile.token,
				...(totpRaw ? { totp_code: totpRaw } : {})
			}
		});

		if (!response.ok || !authData) {
			const parsed = extractApiError(error, 'Unable to sign in.');
			return fail(response.status || 400, {
				mode: 'password',
				email,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		forwardAuthCookiesFromResponse(response, cookies);
		redirect(303, sanitizeRedirectPath(url.searchParams.get('next')));
	},

	requestLoginOtp: async ({ request, fetch }) => {
		const data = await request.formData();
		const email = formString(data, 'email');
		const turnstile = resolveTurnstileToken(data.get('turnstile_token'), PUBLIC_TURNSTILE_SITE_KEY);
		if (!turnstile.ok) {
			return fail(400, {
				mode: 'otp',
				email,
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
				purpose: 'login',
				turnstile_token: turnstile.token
			}
		});

		if (!response.ok || !okData) {
			const parsed = extractApiError(error, 'Unable to send verification code.');
			return fail(response.status || 400, {
				mode: 'otp',
				email,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			mode: 'otp',
			email,
			successMessage: okData.message
		};
	},

	loginOtp: async ({ request, fetch, cookies, url }) => {
		const data = await request.formData();
		const email = formString(data, 'email');
		const otpCode = formString(data, 'otp_code');
		const turnstile = resolveTurnstileToken(data.get('turnstile_token'), PUBLIC_TURNSTILE_SITE_KEY);
		if (!turnstile.ok) {
			return fail(400, {
				mode: 'otp',
				email,
				message: turnstile.message,
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: authData,
			error,
			response
		} = await client.POST('/api/v1/auth/otp/login', {
			body: {
				email,
				otp_code: otpCode,
				client_type: 'web',
				turnstile_token: turnstile.token
			}
		});

		if (!response.ok || !authData) {
			const parsed = extractApiError(error, 'Invalid or expired verification code.');
			return fail(response.status || 400, {
				mode: 'otp',
				email,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		forwardAuthCookiesFromResponse(response, cookies);
		redirect(303, sanitizeRedirectPath(url.searchParams.get('next')));
	},

	requestResetOtp: async ({ request, fetch }) => {
		const data = await request.formData();
		const email = formString(data, 'email');
		const turnstile = resolveTurnstileToken(data.get('turnstile_token'), PUBLIC_TURNSTILE_SITE_KEY);
		if (!turnstile.ok) {
			return fail(400, {
				mode: 'reset',
				email,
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
				purpose: 'password_reset',
				turnstile_token: turnstile.token
			}
		});

		if (!response.ok || !okData) {
			const parsed = extractApiError(error, 'Unable to send reset code.');
			return fail(response.status || 400, {
				mode: 'reset',
				email,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			mode: 'reset',
			email,
			successMessage: okData.message
		};
	},

	confirmReset: async ({ request, fetch }) => {
		const data = await request.formData();
		const email = formString(data, 'email');
		const otpCode = formString(data, 'otp_code');
		const newPassword = rawFormString(data, 'new_password');
		const turnstile = resolveTurnstileToken(data.get('turnstile_token'), PUBLIC_TURNSTILE_SITE_KEY);
		if (!turnstile.ok) {
			return fail(400, {
				mode: 'reset',
				email,
				message: turnstile.message,
				fields: null
			});
		}

		const client = createApiClient({ baseUrl: getServerEnv().apiInternalUrl, fetch });
		const {
			data: okData,
			error,
			response
		} = await client.POST('/api/v1/auth/password-reset/confirm', {
			body: {
				email,
				otp_code: otpCode,
				new_password: newPassword,
				turnstile_token: turnstile.token
			}
		});

		if (!response.ok || !okData) {
			const parsed = extractApiError(error, 'Unable to reset password.');
			return fail(response.status || 400, {
				mode: 'reset',
				email,
				message: parsed.message,
				fields: parsed.fields
			});
		}

		return {
			mode: 'password',
			email,
			successMessage: `${okData.message} Please sign in with your new password.`
		};
	}
};
