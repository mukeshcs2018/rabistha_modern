export function formatOrderStatusLabel(status: string): string {
	switch (status) {
		case 'pending':
			return 'Awaiting Payment';
		case 'paid':
			return 'Paid & Confirmed';
		case 'processing':
			return 'Preparing at Atelier';
		case 'shipped':
			return 'Shipped';
		case 'delivered':
			return 'Delivered';
		case 'expired':
			return 'Reservation Expired';
		case 'cancelled':
			return 'Cancelled';
		default:
			return status;
	}
}

export function formatPaymentStatusLabel(status: string): string {
	switch (status) {
		case 'created':
			return 'Checkout Started';
		case 'authorized':
			return 'Confirming with Bank';
		case 'captured':
			return 'Payment Captured';
		case 'failed':
			return 'Payment Failed';
		case 'refund_required':
			return 'Refund Initiated';
		case 'refunded':
			return 'Refunded';
		default:
			return status;
	}
}

export function formatCountdownMinutesSeconds(
	expiresAtIso: string,
	nowMs = Date.now()
): string | null {
	const expMs = new Date(expiresAtIso).getTime();
	if (Number.isNaN(expMs)) return null;
	const diffSec = Math.floor((expMs - nowMs) / 1000);
	if (diffSec <= 0) return null;
	const mins = Math.floor(diffSec / 60);
	const secs = diffSec % 60;
	return `${String(mins).padStart(2, '0')}:${String(secs).padStart(2, '0')}`;
}
