import { describe, expect, it } from 'vitest';
import { isTrustedInternalApiUrl, parseServerEnv } from './env';

describe('server env configuration', () => {
	it('parses valid API_INTERNAL_URL and ORIGIN from environment values', () => {
		const parsed = parseServerEnv({
			API_INTERNAL_URL: 'http://127.0.0.1:8080/',
			ORIGIN: 'http://127.0.0.1:3000'
		});

		expect(parsed.apiInternalUrl).toBe('http://127.0.0.1:8080');
		expect(parsed.origin).toBe('http://127.0.0.1:3000');
	});

	it('falls back to localhost API URL when API_INTERNAL_URL is omitted', () => {
		const parsed = parseServerEnv({});
		expect(parsed.apiInternalUrl).toBe('http://127.0.0.1:8080');
		expect(parsed.origin).toBeUndefined();
	});

	it('rejects unsupported URL schemes', () => {
		expect(() => parseServerEnv({ API_INTERNAL_URL: 'ftp://127.0.0.1:8080' })).toThrow();
		expect(() => parseServerEnv({ ORIGIN: 'ftp://127.0.0.1:3000' })).toThrow();
	});

	it('matches only the trusted internal API origin', () => {
		expect(
			isTrustedInternalApiUrl('http://127.0.0.1:8080/api/v1/health', 'http://127.0.0.1:8080')
		).toBe(true);
		expect(isTrustedInternalApiUrl('https://evil.example/api', 'http://127.0.0.1:8080')).toBe(
			false
		);
	});
});
