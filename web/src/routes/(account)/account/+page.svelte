<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let submitting = $state(false);
	let canAccessAdmin = $derived(data.user.permissions.includes('admin:dashboard:read'));

	function fieldError(name: string): string | null {
		const fields = form && 'fields' in form ? form.fields : null;
		if (!fields || typeof fields !== 'object') return null;
		const msgs = (fields as Record<string, string[] | undefined>)[name];
		return msgs && msgs.length > 0 ? msgs[0] : null;
	}

	const handleSubmit: SubmitFunction = () => {
		submitting = true;
		return async ({ update }) => {
			submitting = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('My Account')}</title>
</svelte:head>

<section class="mx-auto max-w-4xl space-y-10 px-6 py-16 sm:px-8">
	<div class="flex flex-col gap-6 sm:flex-row sm:items-end sm:justify-between">
		<div class="space-y-2">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Account</p>
			<h1 class="font-serif text-3xl tracking-tight">{data.user.full_name}</h1>
			<p class="text-sm text-muted">{data.user.email}</p>
		</div>

		<div class="flex flex-wrap items-center gap-3">
			<a
				href={resolve('/(account)/orders')}
				class="inline-flex min-h-11 items-center justify-center rounded-sm border border-stone px-4 text-sm text-ink transition-colors duration-200 hover:border-ink"
			>
				Orders &amp; Invoices
			</a>

			<a
				href={resolve('/(account)/account/returns')}
				class="inline-flex min-h-11 items-center justify-center rounded-sm border border-stone px-4 text-sm text-ink transition-colors duration-200 hover:border-ink"
			>
				Returns
			</a>

			<a
				href={resolve('/(account)/account/wishlist')}
				class="inline-flex min-h-11 items-center justify-center rounded-sm border border-stone px-4 text-sm text-ink transition-colors duration-200 hover:border-ink"
			>
				Wishlist
			</a>

			<a
				href={resolve('/(account)/account/measurements')}
				class="inline-flex min-h-11 items-center justify-center rounded-sm border border-stone px-4 text-sm text-ink transition-colors duration-200 hover:border-ink"
			>
				Saved Measurements
			</a>

			<a
				href={resolve('/(shop)/cart')}
				class="inline-flex min-h-11 items-center justify-center rounded-sm border border-stone px-4 text-sm text-ink transition-colors duration-200 hover:border-ink"
			>
				Shopping Bag
			</a>

			{#if canAccessAdmin}
				<a
					href={resolve('/admin')}
					class="inline-flex min-h-11 items-center justify-center rounded-sm border border-terracotta px-4 text-sm font-medium text-terracotta-deep transition-colors duration-200 hover:bg-terracotta hover:text-ivory"
				>
					Studio Admin
				</a>
			{/if}

			<form method="POST" action="?/revokeOtherSessions" {@attach enhance(handleSubmit)}>
				<button
					type="submit"
					disabled={submitting}
					class="inline-flex min-h-11 items-center justify-center rounded-sm border border-stone px-4 text-sm text-ink transition-colors duration-200 hover:border-ink disabled:opacity-60"
				>
					Sign out other devices
				</button>
			</form>

			<form method="POST" action="?/logout">
				<button
					type="submit"
					class="inline-flex min-h-11 items-center justify-center rounded-sm border border-ink px-5 text-sm font-medium text-ink transition-colors duration-200 hover:bg-ink hover:text-ivory"
				>
					Sign out
				</button>
			</form>
		</div>
	</div>

	{#if form && 'message' in form && form.message}
		<div
			role="alert"
			class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{form.message}
		</div>
	{/if}

	{#if form && 'successMessage' in form && form.successMessage}
		<div role="status" class="rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink">
			{form.successMessage}
		</div>
	{/if}

	<div class="grid gap-8 lg:grid-cols-[0.9fr_1.1fr]">
		<div class="space-y-6">
			<div class="rounded-md border border-stone bg-linen/60 p-6">
				<h2 class="font-serif text-lg">Profile &amp; Access</h2>
				<dl class="mt-4 grid gap-3 text-sm">
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">Email verification</dt>
						<dd class="mt-1 text-ink">
							{data.user.email_verified ? 'Verified' : 'Pending verification'}
						</dd>
					</div>
					<div>
						<dt class="text-xs tracking-wider text-muted uppercase">Account roles</dt>
						<dd class="mt-1 text-ink">{data.user.roles.join(', ')}</dd>
					</div>
				</dl>

				<form
					method="POST"
					action="?/updateProfile"
					{@attach enhance(handleSubmit)}
					class="mt-6 space-y-4 border-t border-stone pt-5"
				>
					<div class="space-y-1.5">
						<label for="profile-name" class="block text-xs tracking-wider text-muted uppercase">
							Full name
						</label>
						<input
							id="profile-name"
							name="full_name"
							type="text"
							required
							maxlength="120"
							value={data.user.full_name}
							aria-invalid={fieldError('full_name') ? 'true' : undefined}
							class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
						/>
						{#if fieldError('full_name')}
							<p class="text-xs text-terracotta-deep">{fieldError('full_name')}</p>
						{/if}
					</div>
					<button
						type="submit"
						disabled={submitting}
						class="inline-flex min-h-11 items-center justify-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory transition-colors duration-200 hover:bg-terracotta-deep disabled:opacity-60"
					>
						Save profile
					</button>
				</form>
			</div>

			<div class="space-y-4">
				<h2 class="font-serif text-lg">Saved Delivery Addresses</h2>
				{#if data.addresses.length === 0}
					<p class="rounded-md border border-stone bg-linen/40 p-5 text-sm text-muted">
						No saved Indian delivery addresses yet. Add one on the right for faster checkout.
					</p>
				{:else}
					<ul class="space-y-4">
						{#each data.addresses as addr (addr.id)}
							<li class="rounded-md border border-stone bg-ivory p-5">
								<div class="flex items-start justify-between gap-4">
									<div class="space-y-1 text-sm">
										<div class="flex items-center gap-2">
											<span class="font-medium text-ink">
												{addr.label
													? `${addr.label} — ${addr.recipient_name}`
													: addr.recipient_name}
											</span>
											{#if addr.is_default}
												<span
													class="rounded-sm bg-linen px-2 py-0.5 text-[11px] tracking-wider text-terracotta-deep uppercase"
												>
													Default
												</span>
											{/if}
										</div>
										<p class="text-muted">{addr.line1}</p>
										{#if addr.line2}
											<p class="text-muted">{addr.line2}</p>
										{/if}
										{#if addr.landmark}
											<p class="text-muted">Landmark: {addr.landmark}</p>
										{/if}
										<p class="text-muted">
											{addr.city}, {addr.state} &mdash; {addr.pincode} ({addr.country})
										</p>
										<p class="text-xs text-muted">Phone: {addr.phone}</p>
									</div>
								</div>

								<div class="mt-4 flex flex-wrap gap-3">
									{#if !addr.is_default}
										<form
											method="POST"
											action="?/setDefaultAddress"
											{@attach enhance(handleSubmit)}
										>
											<input type="hidden" name="address_id" value={addr.id} />
											<button
												type="submit"
												disabled={submitting}
												class="inline-flex min-h-11 items-center rounded-sm border border-stone px-3.5 text-xs font-medium text-ink hover:border-ink"
											>
												Set default
											</button>
										</form>
									{/if}
									<form method="POST" action="?/deleteAddress" {@attach enhance(handleSubmit)}>
										<input type="hidden" name="address_id" value={addr.id} />
										<button
											type="submit"
											disabled={submitting}
											class="inline-flex min-h-11 items-center rounded-sm border border-terracotta/40 px-3.5 text-xs font-medium text-terracotta-deep hover:bg-terracotta/10"
										>
											Delete
										</button>
									</form>
								</div>
							</li>
						{/each}
					</ul>
				{/if}
			</div>
		</div>

		<form
			method="POST"
			action="?/createAddress"
			{@attach enhance(handleSubmit)}
			class="h-fit space-y-4 rounded-md border border-stone bg-linen/40 p-6"
		>
			<h2 class="font-serif text-lg">Add Delivery Address (India)</h2>
			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<label for="addr-label" class="block text-xs tracking-wider text-muted uppercase">
						Label (optional)
					</label>
					<input
						id="addr-label"
						name="label"
						type="text"
						maxlength="60"
						placeholder="Home or Atelier"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="addr-recipient" class="block text-xs tracking-wider text-muted uppercase">
						Recipient name
					</label>
					<input
						id="addr-recipient"
						name="recipient_name"
						type="text"
						required
						maxlength="120"
						aria-invalid={fieldError('recipient_name') ? 'true' : undefined}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
					{#if fieldError('recipient_name')}
						<p class="text-xs text-terracotta-deep">{fieldError('recipient_name')}</p>
					{/if}
				</div>
			</div>

			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<label for="addr-phone" class="block text-xs tracking-wider text-muted uppercase">
						Phone number
					</label>
					<input
						id="addr-phone"
						name="phone"
						type="tel"
						required
						placeholder="+91 9876543210"
						aria-invalid={fieldError('phone') ? 'true' : undefined}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
					{#if fieldError('phone')}
						<p class="text-xs text-terracotta-deep">{fieldError('phone')}</p>
					{/if}
				</div>

				<div class="space-y-1.5">
					<label for="addr-pincode" class="block text-xs tracking-wider text-muted uppercase">
						6-digit pincode
					</label>
					<input
						id="addr-pincode"
						name="pincode"
						type="text"
						required
						inputmode="numeric"
						maxlength="6"
						placeholder="560001"
						aria-invalid={fieldError('pincode') ? 'true' : undefined}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
					{#if fieldError('pincode')}
						<p class="text-xs text-terracotta-deep">{fieldError('pincode')}</p>
					{/if}
				</div>
			</div>

			<div class="space-y-1.5">
				<label for="addr-line1" class="block text-xs tracking-wider text-muted uppercase">
					Address line 1
				</label>
				<input
					id="addr-line1"
					name="line1"
					type="text"
					required
					maxlength="200"
					aria-invalid={fieldError('line1') ? 'true' : undefined}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
				/>
				{#if fieldError('line1')}
					<p class="text-xs text-terracotta-deep">{fieldError('line1')}</p>
				{/if}
			</div>

			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<label for="addr-line2" class="block text-xs tracking-wider text-muted uppercase">
						Address line 2 (optional)
					</label>
					<input
						id="addr-line2"
						name="line2"
						type="text"
						maxlength="200"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>

				<div class="space-y-1.5">
					<label for="addr-landmark" class="block text-xs tracking-wider text-muted uppercase">
						Landmark (optional)
					</label>
					<input
						id="addr-landmark"
						name="landmark"
						type="text"
						maxlength="160"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>
			</div>

			<div class="grid gap-4 sm:grid-cols-2">
				<div class="space-y-1.5">
					<label for="addr-city" class="block text-xs tracking-wider text-muted uppercase">
						City
					</label>
					<input
						id="addr-city"
						name="city"
						type="text"
						required
						maxlength="100"
						aria-invalid={fieldError('city') ? 'true' : undefined}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
					{#if fieldError('city')}
						<p class="text-xs text-terracotta-deep">{fieldError('city')}</p>
					{/if}
				</div>

				<div class="space-y-1.5">
					<label for="addr-state" class="block text-xs tracking-wider text-muted uppercase">
						State
					</label>
					<input
						id="addr-state"
						name="state"
						type="text"
						required
						maxlength="100"
						aria-invalid={fieldError('state') ? 'true' : undefined}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
					{#if fieldError('state')}
						<p class="text-xs text-terracotta-deep">{fieldError('state')}</p>
					{/if}
				</div>
			</div>

			<label class="flex min-h-11 items-center gap-2.5 text-sm text-ink">
				<input type="checkbox" name="is_default" class="size-4 accent-ink" />
				<span>Set as default shipping address</span>
			</label>

			<button
				type="submit"
				disabled={submitting}
				class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory transition-colors duration-200 hover:bg-terracotta-deep disabled:opacity-60"
			>
				Save address
			</button>
		</form>
	</div>
</section>
