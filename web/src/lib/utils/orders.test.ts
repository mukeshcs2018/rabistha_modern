import { describe, expect, it } from 'vitest';
import {
	formatCountdownMinutesSeconds,
	formatOrderStatusLabel,
	formatPaymentStatusLabel,
	formatRefundStatusLabel,
	getAllowedAdminNextStatuses,
	parseRupeesInputToPaise,
	parseSafeTrackingUrl
} from './orders.ts';

describe('orders formatting helpers', () => {
	it('formats order, payment, and refund statuses clearly', () => {
		expect(formatOrderStatusLabel('pending')).toBe('Awaiting Payment');
		expect(formatOrderStatusLabel('paid')).toBe('Paid & Confirmed');
		expect(formatPaymentStatusLabel('authorized')).toBe('Confirming with Bank');
		expect(formatPaymentStatusLabel('refund_required')).toBe('Refund Initiated');
		expect(formatRefundStatusLabel('failed')).toBe('Failed (Retry Available)');
	});

	it('formats active reservation countdowns and returns null when expired', () => {
		const base = Date.UTC(2027, 0, 2, 10, 0, 0);
		const future = new Date(base + 125_000).toISOString();
		const past = new Date(base - 1_000).toISOString();

		expect(formatCountdownMinutesSeconds(future, base)).toBe('02:05');
		expect(formatCountdownMinutesSeconds(past, base)).toBeNull();
	});

	it('enforces transition rules, safe HTTPS tracking URLs, and rupee-to-paise parsing', () => {
		expect(getAllowedAdminNextStatuses('paid')).toEqual(['processing', 'shipped']);
		expect(getAllowedAdminNextStatuses('processing')).toEqual(['shipped']);
		expect(getAllowedAdminNextStatuses('shipped')).toEqual(['delivered']);
		expect(getAllowedAdminNextStatuses('delivered')).toEqual([]);

		expect(parseSafeTrackingUrl('https://track.bluedart.example/123')).toBe(
			'https://track.bluedart.example/123'
		);
		expect(parseSafeTrackingUrl('http://insecure.example/123')).toBeNull();
		expect(parseSafeTrackingUrl('javascript:alert(1)')).toBeNull();

		expect(parseRupeesInputToPaise('')).toBe(0);
		expect(parseRupeesInputToPaise('2500')).toBe(250_000);
		expect(parseRupeesInputToPaise('210.5')).toBe(21_050);
		expect(parseRupeesInputToPaise('10.123')).toBeNull();
		expect(parseRupeesInputToPaise('-5')).toBeNull();
	});
});
