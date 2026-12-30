import { describe, expect, it } from 'vitest';
import { isTrustedInternalApiUrl } from './env';

describe('isTrustedInternalApiUrl', () => {
	it('matches only the trusted internal API origin', () => {
		expect(
			isTrustedInternalApiUrl('http://127.0.0.1:8080/api/v1/health', 'http://127.0.0.1:8080')
		).toBe(true);
		expect(isTrustedInternalApiUrl('https://evil.example/api', 'http://127.0.0.1:8080')).toBe(
			false
		);
		expect(isTrustedInternalApiUrl('not-a-url', 'http://127.0.0.1:8080')).toBe(false);
	});
});
