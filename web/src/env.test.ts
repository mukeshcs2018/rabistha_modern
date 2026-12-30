import { describe, expect, it } from 'vitest';
import { variables } from './env';

describe('SvelteKit env schema (src/env.ts)', () => {
	it('parses valid API_INTERNAL_URL and ORIGIN from environment values', async () => {
		const apiResult =
			await variables.API_INTERNAL_URL.schema['~standard'].validate('http://127.0.0.1:8080/');
		expect(apiResult).toEqual({ value: 'http://127.0.0.1:8080' });

		const originResult =
			await variables.ORIGIN.schema['~standard'].validate('http://127.0.0.1:3000/');
		expect(originResult).toEqual({ value: 'http://127.0.0.1:3000' });
	});

	it('falls back to localhost API URL when API_INTERNAL_URL is omitted and treats blank ORIGIN as undefined', async () => {
		const apiResult = await variables.API_INTERNAL_URL.schema['~standard'].validate(undefined);
		expect(apiResult).toEqual({ value: 'http://127.0.0.1:8080' });

		const originUndefined = await variables.ORIGIN.schema['~standard'].validate(undefined);
		expect(originUndefined).toEqual({ value: undefined });

		const originBlank = await variables.ORIGIN.schema['~standard'].validate('   ');
		expect(originBlank).toEqual({ value: undefined });
	});

	it('rejects invalid URLs and unsupported schemes', async () => {
		const badApi =
			await variables.API_INTERNAL_URL.schema['~standard'].validate('ftp://127.0.0.1:8080');
		expect('issues' in badApi && (badApi.issues?.length ?? 0) > 0).toBe(true);

		const badOrigin = await variables.ORIGIN.schema['~standard'].validate('ftp://127.0.0.1:3000');
		expect('issues' in badOrigin && (badOrigin.issues?.length ?? 0) > 0).toBe(true);
	});
});
