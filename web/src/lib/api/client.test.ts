import { describe, expect, it } from 'vitest';
import { createApiClient, extractApiError } from './client';

describe('OpenAPI client wrapper', () => {
	it('sends requests through provided fetch with configured baseUrl', async () => {
		let requestedUrl = '';
		const mockFetch: typeof fetch = (input) => {
			requestedUrl = input instanceof Request ? input.url : String(input);
			return Promise.resolve(
				new Response(
					JSON.stringify({
						user: {
							id: '00000000-0000-4000-8000-000000000001',
							email: 'asha@rabistha.test',
							full_name: 'Asha Sharma',
							email_verified: true,
							roles: ['customer'],
							permissions: ['profile:read']
						}
					}),
					{
						status: 200,
						headers: { 'content-type': 'application/json' }
					}
				)
			);
		};

		const client = createApiClient({
			baseUrl: 'http://127.0.0.1:8080',
			fetch: mockFetch
		});
		const { data, error } = await client.GET('/api/v1/me');

		expect(requestedUrl).toBe('http://127.0.0.1:8080/api/v1/me');
		expect(error).toBeUndefined();
		expect(data?.user.email).toBe('asha@rabistha.test');
	});

	it('extracts standard backend error envelopes and handles unexpected payloads safely', () => {
		const parsed = extractApiError(
			{
				error: {
					code: 'VALIDATION_ERROR',
					message: 'Validation failed.',
					fields: { email: ['must be a valid email address'] }
				}
			},
			'Fallback'
		);
		expect(parsed).toEqual({
			code: 'VALIDATION_ERROR',
			message: 'Validation failed.',
			fields: { email: ['must be a valid email address'] }
		});

		expect(extractApiError(null, 'Something went wrong.')).toEqual({
			code: 'UNKNOWN_ERROR',
			message: 'Something went wrong.',
			fields: null
		});
	});
});
