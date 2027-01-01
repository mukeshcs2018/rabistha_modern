import { describe, expect, it } from 'vitest';
import {
	formatCountdownMinutesSeconds,
	formatOrderStatusLabel,
	formatPaymentStatusLabel
} from './orders.ts';

describe('orders formatting helpers', () => {
	it('formats order and payment statuses clearly', () => {
		expect(formatOrderStatusLabel('pending')).toBe('Awaiting Payment');
		expect(formatOrderStatusLabel('paid')).toBe('Paid & Confirmed');
		expect(formatPaymentStatusLabel('authorized')).toBe('Confirming with Bank');
		expect(formatPaymentStatusLabel('refund_required')).toBe('Refund Initiated');
	});

	it('formats active reservation countdowns and returns null when expired', () => {
		const base = Date.UTC(2027, 0, 2, 10, 0, 0);
		const future = new Date(base + 125_000).toISOString();
		const past = new Date(base - 1_000).toISOString();

		expect(formatCountdownMinutesSeconds(future, base)).toBe('02:05');
		expect(formatCountdownMinutesSeconds(past, base)).toBeNull();
	});
});
