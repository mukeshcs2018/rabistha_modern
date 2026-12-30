import { defineEnvVars } from '@sveltejs/kit/env';

function parseOptionalOrigin(value: string | undefined): string | undefined {
	const raw = value?.trim();
	if (!raw) return undefined;
	const parsed = new URL(raw);
	if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
		throw new Error(`Invalid ORIGIN protocol: ${parsed.protocol}`);
	}
	return parsed.origin;
}

function parseApiInternalUrl(value: string | undefined): string {
	const raw = (value ?? 'http://127.0.0.1:8080').trim();
	const parsed = new URL(raw);
	if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
		throw new Error(`Invalid API_INTERNAL_URL protocol: ${parsed.protocol}`);
	}
	return parsed.origin;
}

export const variables = defineEnvVars({
	API_INTERNAL_URL: {
		schema: parseApiInternalUrl,
		description: 'Base URL for server-side requests to the Rust API on localhost.'
	},
	ORIGIN: {
		schema: parseOptionalOrigin,
		description: 'Public origin URL used by adapter-node for CSRF origin checks.'
	}
});
