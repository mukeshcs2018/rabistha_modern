<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { deserialize, enhance } from '$app/forms';
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { SvelteURLSearchParams } from 'svelte/reactivity';
	import type { ApiSchemas } from '#lib/api/client.ts';
	import { formatInrFromPaise, formatPageTitle } from '#lib/utils/format.ts';
	import { formatWeightKgOrGrams } from '#lib/utils/shipping.ts';
	import type { PageProps } from './$types';

	type CheckoutInit = ApiSchemas['CheckoutInitResponse'];
	type PaymentVerification = ApiSchemas['PaymentVerificationResponse'];
	type OrderDetail = ApiSchemas['OrderDetailDto'];

	interface RazorpaySuccessPayload {
		razorpay_order_id: string;
		razorpay_payment_id: string;
		razorpay_signature: string;
	}

	interface RazorpayFailurePayload {
		error?: {
			description?: string;
		};
	}

	interface RazorpayInstance {
		open: () => void;
		on: (event: 'payment.failed', cb: (resp: RazorpayFailurePayload) => void) => void;
	}

	type RazorpayConstructor = new (options: Record<string, unknown>) => RazorpayInstance;

	let { data, form }: PageProps = $props();

	let selectedAddressId = $state(
		(() => data.summary?.selected_address_id ?? data.summary?.addresses[0]?.id ?? '')()
	);
	let idempotencyKey = $state(
		(() =>
			typeof crypto !== 'undefined' && crypto.randomUUID
				? crypto.randomUUID()
				: String(Date.now()))()
	);

	let submitting = $state(false);
	let showAddAddress = $state((() => (data.summary?.addresses.length ?? 0) === 0)());
	let paymentPhase = $state<'idle' | 'confirming' | 'failed' | 'dismissed'>('idle');
	let paymentNotice = $state<string | null>(null);
	let activeCheckout = $state<CheckoutInit | null>(null);

	function resetIdempotencyKey() {
		idempotencyKey =
			typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : String(Date.now());
	}

	let razorpayScriptPromise: Promise<RazorpayConstructor> | null = null;
	function loadRazorpayScript(): Promise<RazorpayConstructor> {
		if (typeof window === 'undefined') {
			return Promise.reject(new Error('Razorpay checkout is only available in the browser.'));
		}
		const win = window as unknown as { Razorpay?: RazorpayConstructor };
		if (win.Razorpay) {
			return Promise.resolve(win.Razorpay);
		}
		if (!razorpayScriptPromise) {
			razorpayScriptPromise = new Promise((resolvePromise, rejectPromise) => {
				const script = document.createElement('script');
				script.src = 'https://checkout.razorpay.com/v1/checkout.js';
				script.async = true;
				script.onload = () => {
					const loaded = (window as unknown as { Razorpay?: RazorpayConstructor }).Razorpay;
					if (loaded) {
						resolvePromise(loaded);
					} else {
						rejectPromise(new Error('Razorpay SDK failed to initialize.'));
					}
				};
				script.onerror = () => {
					razorpayScriptPromise = null;
					rejectPromise(new Error('Unable to load Razorpay Checkout script.'));
				};
				document.head.appendChild(script);
			});
		}
		return razorpayScriptPromise;
	}

	async function postFormAction(actionPath: string, body: Record<string, string>) {
		const res = await fetch(actionPath, {
			method: 'POST',
			headers: {
				'content-type': 'application/x-www-form-urlencoded',
				'x-sveltekit-action': 'true'
			},
			body: new SvelteURLSearchParams(body).toString()
		});
		return deserialize(await res.text());
	}

	async function pollOrderUntilPaid(orderId: string) {
		for (let i = 0; i < 12; i += 1) {
			await new Promise((r) => setTimeout(r, 2500));
			try {
				const result = await postFormAction('?/checkOrderStatus', { order_id: orderId });
				if (result.type === 'success' && result.data && 'order' in result.data) {
					const ord = result.data.order as OrderDetail;
					if (ord.status === 'paid' || ord.status === 'processing') {
						await goto(resolve('/(account)/orders/[id]', { id: orderId }));
						return;
					}
					if (ord.status === 'expired' || ord.status === 'cancelled') {
						paymentPhase = 'failed';
						paymentNotice =
							'Order reservation expired or refunded. Please check your order summary.';
						return;
					}
				}
			} catch {
				// Retry cleanly on transient network blip
			}
		}
		await goto(resolve('/(account)/orders/[id]', { id: orderId }));
	}

	async function verifySignatureAndAdvance(
		checkoutInit: CheckoutInit,
		rzpResp: RazorpaySuccessPayload
	) {
		paymentPhase = 'confirming';
		paymentNotice = 'Confirming payment with Razorpay. Please do not close this window.';
		try {
			const res = await postFormAction('?/verifyPayment', {
				order_id: checkoutInit.order.id,
				razorpay_order_id: rzpResp.razorpay_order_id,
				razorpay_payment_id: rzpResp.razorpay_payment_id,
				razorpay_signature: rzpResp.razorpay_signature
			});

			if (res.type === 'success' && res.data && 'verification' in res.data) {
				const ver = res.data.verification as PaymentVerification;
				if (!ver.confirming && ver.order_status === 'paid') {
					await goto(resolve('/(account)/orders/[id]', { id: ver.order_id }));
					return;
				}
				if (!ver.confirming && ver.payment_status === 'failed') {
					paymentPhase = 'failed';
					paymentNotice = ver.message;
					return;
				}
				paymentPhase = 'confirming';
				paymentNotice = ver.message;
				await pollOrderUntilPaid(ver.order_id);
				return;
			}

			if (res.type === 'failure' && res.data && 'message' in res.data) {
				paymentPhase = 'failed';
				paymentNotice = String(res.data.message);
				return;
			}
		} catch {
			paymentPhase = 'failed';
			paymentNotice =
				'Could not reach server to verify payment immediately. You can check status on your order page.';
		}
	}

	async function openRazorpayModal(checkoutInit: CheckoutInit) {
		activeCheckout = checkoutInit;
		paymentPhase = 'idle';
		paymentNotice = null;
		try {
			const Razorpay = await loadRazorpayScript();
			const options: Record<string, unknown> = {
				key: checkoutInit.razorpay.key_id,
				amount: checkoutInit.razorpay.amount_paise,
				currency: checkoutInit.razorpay.currency,
				name: 'Rabistha',
				description: `Order ${checkoutInit.order.order_number}`,
				order_id: checkoutInit.razorpay.razorpay_order_id,
				prefill: {
					name: checkoutInit.razorpay.prefill_name,
					email: checkoutInit.razorpay.prefill_email,
					contact: checkoutInit.razorpay.prefill_contact
				},
				theme: { color: '#1F1B18' },
				handler: (resp: RazorpaySuccessPayload) => {
					void verifySignatureAndAdvance(checkoutInit, resp);
				},
				modal: {
					ondismiss: () => {
						if (paymentPhase !== 'confirming') {
							paymentPhase = 'dismissed';
							paymentNotice =
								'Payment window closed before completion. Your items stay reserved briefly so you can retry.';
						}
					}
				}
			};
			const rzp = new Razorpay(options);
			rzp.on('payment.failed', (failure: RazorpayFailurePayload) => {
				paymentPhase = 'failed';
				paymentNotice =
					failure.error?.description ??
					'Payment failed at your bank or card issuer. Please retry or cancel your pending reservation.';
			});
			rzp.open();
		} catch (err) {
			paymentPhase = 'failed';
			paymentNotice =
				err instanceof Error ? err.message : 'Unable to initialize Razorpay checkout.';
		}
	}

	let addressFormEl = $state<HTMLFormElement | null>(null);

	function handleAddressChange(addressId: string) {
		selectedAddressId = addressId;
		resetIdempotencyKey();
		addressFormEl?.requestSubmit();
	}

	const handleStartPayment: SubmitFunction = () => {
		submitting = true;
		paymentNotice = null;
		return async ({ result, update }) => {
			submitting = false;
			if (result.type === 'success' && result.data && 'checkoutInit' in result.data) {
				const initPayload = result.data.checkoutInit as CheckoutInit;
				await openRazorpayModal(initPayload);
				return;
			}
			await update({ reset: false });
		};
	};

	const handleSimpleSubmit: SubmitFunction = () => {
		submitting = true;
		return async ({ result, update }) => {
			submitting = false;
			if (result.type === 'success' && result.data && 'createdAddress' in result.data) {
				const addr = result.data.createdAddress as ApiSchemas['AddressDto'];
				showAddAddress = false;
				await update({ reset: false });
				selectedAddressId = addr.id;
				addressFormEl?.requestSubmit();
				return;
			}
			await update({ reset: false });
		};
	};

	let checkoutBlockedReason = $derived.by(() => {
		const summary = data.summary;
		if (!summary) return 'Checkout summary unavailable.';
		if (summary.cart.items.length === 0) return 'Your shopping bag is empty.';
		if (summary.cart.has_ambiguous_gst_items || summary.tax_blocked_reason) {
			return (
				summary.tax_blocked_reason ??
				'One or more garments fall in the ambiguous GST band (Rs 2,625.01–Rs 2,950.00).'
			);
		}
		if (
			summary.cart.has_unavailable_items ||
			summary.cart.items.some((item) => !item.is_available)
		) {
			return 'One or more items in your bag are out of stock or unavailable.';
		}
		if (!selectedAddressId) return 'Please select or add a delivery address.';
		if (summary.shipping && !summary.shipping.serviceable) {
			return summary.shipping.message;
		}
		if (!summary.razorpay_configured) {
			return 'Payment gateway is not configured on the server yet.';
		}
		return null;
	});
</script>

<svelte:head>
	<title>{formatPageTitle('Checkout')}</title>
</svelte:head>

<section class="mx-auto max-w-6xl space-y-8 px-6 py-12 sm:px-8">
	<div class="flex flex-wrap items-end justify-between gap-4 border-b border-stone pb-6">
		<div class="space-y-1.5">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Prepaid Indian Checkout</p>
			<h1 class="font-serif text-3xl tracking-tight text-ink sm:text-4xl">Complete Your Order</h1>
			<p class="text-sm text-muted">
				All taxes and pincode shipping rates are shown transparently before payment.
			</p>
		</div>

		<a
			href={resolve('/(shop)/cart')}
			class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
		>
			&larr; Back to Bag
		</a>
	</div>

	{#if data.loadError}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{data.loadError}
		</div>
	{/if}

	{#if data.paymentError}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			Previous payment callback could not be verified ({data.paymentError}). You can safely retry
			below.
		</div>
	{/if}

	{#if form && 'message' in form && form.message}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{form.message}
		</div>
	{/if}

	{#if paymentPhase === 'confirming'}
		<div
			role="status"
			aria-live="polite"
			class="space-y-3 rounded-md border border-ink bg-linen p-6 text-sm text-ink"
		>
			<p class="font-serif text-xl">Confirming payment with Razorpay&hellip;</p>
			<p class="text-muted">
				{paymentNotice ?? 'Waiting for payment confirmation from our server.'}
			</p>
			{#if activeCheckout}
				<p class="text-xs text-muted">
					Order Reference: <span class="font-mono text-ink">
						{activeCheckout.order.order_number}
					</span>
				</p>
			{/if}
		</div>
	{:else if paymentNotice}
		<div
			role="alert"
			class="space-y-3 rounded-sm border border-terracotta/40 bg-terracotta/10 p-4 text-sm text-terracotta-deep"
		>
			<p>{paymentNotice}</p>
			{#if activeCheckout}
				<div class="flex flex-wrap gap-3">
					<button
						type="button"
						onclick={() => activeCheckout && void openRazorpayModal(activeCheckout)}
						class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
					>
						Retry Payment
					</button>
					<form method="POST" action="?/cancelPendingOrder" {@attach enhance(handleSimpleSubmit)}>
						<input type="hidden" name="order_id" value={activeCheckout.order.id} />
						<button
							type="submit"
							disabled={submitting}
							class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs tracking-wider text-ink uppercase hover:bg-ivory"
						>
							Release Reservation &amp; Return to Bag
						</button>
					</form>
				</div>
			{/if}
		</div>
	{/if}

	{#if data.summary && data.summary.cart.items.length === 0}
		<div class="space-y-4 rounded-md border border-stone bg-linen/50 p-10 text-center">
			<h2 class="font-serif text-2xl text-ink">Your shopping bag is currently empty</h2>
			<a
				href={resolve('/(shop)')}
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-6 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
			>
				Explore Collections
			</a>
		</div>
	{:else if data.summary}
		<div class="grid gap-10 lg:grid-cols-[1.35fr_0.95fr] lg:items-start">
			<div class="space-y-8">
				{#if data.summary.pending_order}
					<div class="space-y-3 rounded-md border border-stone bg-linen/70 p-5 text-sm">
						<div class="flex flex-wrap items-center justify-between gap-2">
							<p class="font-medium text-ink">
								Unpaid Pending Reservation:
								<span class="font-mono">{data.summary.pending_order.order_number}</span>
							</p>
							<span class="text-xs text-muted">
								{formatInrFromPaise(data.summary.pending_order.grand_total_paise)}
							</span>
						</div>
						<div class="flex flex-wrap gap-3">
							<a
								href={resolve('/(account)/orders/[id]', {
									id: data.summary.pending_order.id
								})}
								class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium tracking-wider text-ink uppercase hover:bg-ink hover:text-ivory"
							>
								Resume or Inspect Order
							</a>
							<form
								method="POST"
								action="?/cancelPendingOrder"
								{@attach enhance(handleSimpleSubmit)}
							>
								<input type="hidden" name="order_id" value={data.summary.pending_order.id} />
								<button
									type="submit"
									disabled={submitting}
									class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-muted uppercase hover:border-ink hover:text-ink"
								>
									Cancel Unpaid Reservation
								</button>
							</form>
						</div>
					</div>
				{/if}

				<div class="space-y-4">
					<div class="flex flex-wrap items-center justify-between gap-2">
						<h2 class="font-serif text-2xl text-ink">1. Delivery Address (India)</h2>
						<button
							type="button"
							onclick={() => (showAddAddress = !showAddAddress)}
							class="inline-flex min-h-11 items-center rounded-sm border border-stone px-4 text-xs tracking-wider text-ink uppercase hover:border-ink"
						>
							{showAddAddress ? 'Hide Address Form' : '+ Add New Address'}
						</button>
					</div>

					{#if data.summary.addresses.length > 0}
						<form
							method="GET"
							action={resolve('/(checkout)/checkout')}
							bind:this={addressFormEl}
							class="grid gap-3 sm:grid-cols-2"
						>
							{#each data.summary.addresses as addr (addr.id)}
								<label
									class={`flex cursor-pointer gap-3 rounded-md border p-4 text-sm transition-colors ${
										selectedAddressId === addr.id
											? 'border-ink bg-linen'
											: 'border-stone bg-ivory hover:border-ink/60'
									}`}
								>
									<input
										type="radio"
										name="address_id"
										value={addr.id}
										checked={selectedAddressId === addr.id}
										onchange={() => handleAddressChange(addr.id)}
										class="mt-1 h-4 w-4"
									/>
									<span class="space-y-1">
										<span class="block font-medium text-ink">
											{addr.recipient_name}
											{#if addr.label}
												<span class="ml-1 text-xs font-normal text-muted">({addr.label})</span>
											{/if}
										</span>
										<span class="block text-xs text-muted">
											{addr.line1}{addr.line2 ? `, ${addr.line2}` : ''}
										</span>
										<span class="block text-xs text-muted">
											{addr.city}, {addr.state} &ndash;
											<strong class="text-ink">{addr.pincode}</strong>
										</span>
										<span class="block text-xs text-muted">Phone: {addr.phone}</span>
									</span>
								</label>
							{/each}
						</form>
					{/if}

					{#if showAddAddress}
						<form
							method="POST"
							action="?/createAddress"
							{@attach enhance(handleSimpleSubmit)}
							class="space-y-4 rounded-md border border-stone bg-linen/50 p-5"
						>
							<h3 class="font-serif text-lg text-ink">Save Indian Delivery Address</h3>
							<div class="grid gap-3 sm:grid-cols-2">
								<input
									name="label"
									type="text"
									placeholder="Label (e.g. Home, Studio)"
									aria-label="Address label"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
								<input
									name="recipient_name"
									type="text"
									required
									placeholder="Full recipient name"
									aria-label="Recipient name"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
								<input
									name="phone"
									type="tel"
									required
									placeholder="10-digit mobile number"
									aria-label="Phone number"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
								<input
									name="pincode"
									type="text"
									inputmode="numeric"
									maxlength="6"
									required
									placeholder="6-digit Indian pincode"
									aria-label="Pincode"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
								<input
									name="line1"
									type="text"
									required
									placeholder="House / Flat / Street address"
									aria-label="Address line 1"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm sm:col-span-2"
								/>
								<input
									name="line2"
									type="text"
									placeholder="Apartment / Locality (optional)"
									aria-label="Address line 2"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
								<input
									name="landmark"
									type="text"
									placeholder="Landmark (optional)"
									aria-label="Landmark"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
								<input
									name="city"
									type="text"
									required
									placeholder="City"
									aria-label="City"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
								<input
									name="state"
									type="text"
									required
									placeholder="State (e.g. Rajasthan, Delhi)"
									aria-label="State"
									class="min-h-11 rounded-sm border border-stone bg-ivory px-3 text-sm"
								/>
							</div>

							<div class="flex flex-wrap items-center justify-between gap-3">
								<label class="inline-flex min-h-11 items-center gap-2 text-sm text-ink">
									<input type="checkbox" name="is_default" checked class="h-4 w-4" />
									<span>Set as default delivery address</span>
								</label>
								<button
									type="submit"
									disabled={submitting}
									class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-xs font-medium tracking-wider text-ivory uppercase hover:bg-terracotta-deep"
								>
									Save Address
								</button>
							</div>
						</form>
					{/if}
				</div>

				<div class="space-y-4">
					<h2 class="font-serif text-2xl text-ink">2. Garments in Order</h2>
					<ul class="divide-y divide-stone rounded-md border border-stone bg-ivory">
						{#each data.summary.cart.items as item (item.id)}
							<li class="flex flex-wrap items-start justify-between gap-4 p-4 text-sm">
								<div class="space-y-1">
									<p class="font-serif text-base text-ink">{item.product_title}</p>
									<p class="text-xs text-muted">
										{item.color_name} &bull; {item.is_custom_size
											? 'Custom Tailored'
											: `Size ${item.size_label}`} &bull; Qty {item.quantity}
									</p>
								</div>
								<p class="font-medium text-ink">{formatInrFromPaise(item.line_total_paise)}</p>
							</li>
						{/each}
					</ul>
				</div>
			</div>

			<aside class="space-y-5 rounded-md border border-stone bg-linen/70 p-6">
				<h2 class="font-serif text-2xl text-ink">Order &amp; Tax Summary</h2>

				<dl class="space-y-3 border-b border-stone pb-4 text-sm">
					<div class="flex items-center justify-between gap-2">
						<dt class="text-muted">Garments Subtotal</dt>
						<dd class="font-medium text-ink">
							{formatInrFromPaise(data.summary.cart.subtotal_paise)}
						</dd>
					</div>

					<div class="flex items-center justify-between gap-2">
						<dt class="text-muted">Shipping (Prepaid India-only)</dt>
						{#if data.summary.shipping?.serviceable}
							<dd class="font-medium text-ink">
								{data.summary.shipping.shipping_paise === 0
									? 'Free shipping (₹0)'
									: formatInrFromPaise(data.summary.shipping.shipping_paise)}
							</dd>
						{:else}
							<dd class="text-terracotta-deep">Unavailable</dd>
						{/if}
					</div>

					{#if data.summary.tax}
						<div class="flex items-center justify-between gap-2">
							<dt class="text-muted">Taxes (included)</dt>
							{#if data.summary.tax.supply_type === 'intra_state'}
								<dd class="text-right text-ink">
									CGST {formatInrFromPaise(data.summary.tax.total_cgst_paise)} + SGST
									{formatInrFromPaise(data.summary.tax.total_sgst_paise)}
								</dd>
							{:else if data.summary.tax.supply_type === 'inter_state'}
								<dd class="text-right text-ink">
									IGST {formatInrFromPaise(data.summary.tax.total_igst_paise)}
								</dd>
							{:else}
								<dd class="text-right text-muted">
									{formatInrFromPaise(data.summary.tax.total_gst_paise)} included
								</dd>
							{/if}
						</div>
					{/if}

					<div class="flex items-center justify-between border-t border-stone pt-3 text-base">
						<dt class="font-medium text-ink">Total Payable</dt>
						<dd class="font-serif text-xl font-medium text-ink">
							{formatInrFromPaise(
								data.summary.tax?.grand_total_paise ??
									data.summary.cart.subtotal_paise + (data.summary.shipping?.shipping_paise ?? 0)
							)}
						</dd>
					</div>
				</dl>

				{#if data.summary.shipping}
					<div class="space-y-1 text-xs leading-relaxed text-muted">
						{#if data.summary.shipping.serviceable}
							<p>
								Estimated transit:
								<strong class="text-ink">
									{data.summary.shipping.delivery_days_min}&ndash;{data.summary.shipping
										.delivery_days_max} business days
								</strong>
								({formatWeightKgOrGrams(data.summary.shipping.billable_weight_grams)} billable).
							</p>
						{:else}
							<p role="alert" class="text-terracotta-deep">{data.summary.shipping.message}</p>
						{/if}
					</div>
				{/if}

				{#if data.summary.cart.has_custom_items}
					<p class="text-xs leading-relaxed text-muted">
						Custom-sized garments add {data.summary.cart.custom_lead_time_days_min}&ndash;{data
							.summary.cart.custom_lead_time_days_max} extra business days for studio tailoring.
					</p>
				{/if}

				{#if checkoutBlockedReason}
					<div
						role="alert"
						class="rounded-sm border border-terracotta/40 bg-terracotta/10 p-3 text-xs text-terracotta-deep"
					>
						{checkoutBlockedReason}
					</div>
				{/if}

				<form method="POST" action="?/startPayment" {@attach enhance(handleStartPayment)}>
					<input type="hidden" name="address_id" value={selectedAddressId} />
					<input type="hidden" name="idempotency_key" value={idempotencyKey} />

					<button
						type="submit"
						disabled={submitting || paymentPhase === 'confirming' || Boolean(checkoutBlockedReason)}
						class="inline-flex min-h-12 w-full items-center justify-center rounded-sm bg-ink px-6 text-sm font-medium tracking-wider text-ivory uppercase transition-colors hover:bg-terracotta-deep disabled:cursor-not-allowed disabled:opacity-55"
					>
						{#if submitting}
							Reserving Stock &amp; Opening Razorpay&hellip;
						{:else}
							Pay Securely via Razorpay
						{/if}
					</button>
				</form>

				<p class="text-[11px] leading-relaxed text-muted">
					Prepaid orders only (no Cash on Delivery). Inventory is reserved for 15 minutes once
					payment begins.
				</p>
			</aside>
		</div>
	{/if}
</section>
