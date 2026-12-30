import createClient from 'openapi-fetch';
import type { components, paths } from './schema.d.ts';

export type ApiPaths = paths;
export type ApiSchemas = components['schemas'];
export type AuthUser = ApiSchemas['AuthUserDto'];
export type AuthResponse = ApiSchemas['AuthResponse'];
export type ApiErrorEnvelope = ApiSchemas['ErrorEnvelope'];

export interface CreateApiClientOptions {
	baseUrl?: string;
	fetch?: typeof globalThis.fetch;
}

export function createApiClient(options: CreateApiClientOptions = {}) {
	return createClient<paths>({
		baseUrl: options.baseUrl ?? '',
		...(options.fetch ? { fetch: options.fetch } : {})
	});
}

export interface ParsedApiError {
	code: string;
	message: string;
	fields: Record<string, string[]> | null;
}

function isStringArrayRecord(value: unknown): value is Record<string, string[]> {
	if (typeof value !== 'object' || value === null) return false;
	for (const entry of Object.values(value)) {
		if (!Array.isArray(entry) || !entry.every((item) => typeof item === 'string')) {
			return false;
		}
	}
	return true;
}

export function extractApiError(error: unknown, fallbackMessage: string): ParsedApiError {
	if (typeof error === 'object' && error !== null && 'error' in error) {
		const inner = (error as { error?: unknown }).error;
		if (typeof inner === 'object' && inner !== null) {
			const record = inner as Record<string, unknown>;
			const code = typeof record.code === 'string' ? record.code : 'UNKNOWN_ERROR';
			const message = typeof record.message === 'string' ? record.message : fallbackMessage;
			const fields = isStringArrayRecord(record.fields) ? record.fields : null;
			return { code, message, fields };
		}
	}

	return {
		code: 'UNKNOWN_ERROR',
		message: fallbackMessage,
		fields: null
	};
}
