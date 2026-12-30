<script lang="ts">
	import { enhance, type SubmitFunction } from '$app/forms';
	import { resolve } from '$app/paths';
	import TurnstileField from '#lib/components/ui/TurnstileField.svelte';
	import { formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();

	let email = $derived(form?.email ?? '');
	let fullName = $derived(form?.fullName ?? '');
	let submitting = $state(false);
	let resetCounter = $state(0);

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
			resetCounter += 1;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Create account')}</title>
</svelte:head>

<section class="mx-auto max-w-md px-6 py-16 sm:px-8">
	<div class="space-y-3">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Account</p>
		<h1 class="font-serif text-3xl tracking-tight">Create your Rabistha account</h1>
		<p class="text-sm leading-relaxed text-muted">
			Verify your email with a one-time code, then choose a password.
		</p>
	</div>

	{#if form && 'message' in form && form.message}
		<div
			role="alert"
			class="mt-6 rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{form.message}
		</div>
	{/if}

	{#if form && 'successMessage' in form && form.successMessage}
		<div
			role="status"
			class="mt-6 rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink"
		>
			{form.successMessage}
		</div>
	{/if}

	<form
		method="POST"
		action="?/requestOtp"
		{@attach enhance(handleSubmit)}
		class="mt-8 space-y-4 rounded-md border border-stone bg-linen/50 p-5"
	>
		<h2 class="font-serif text-base">Step 1: Verify your email</h2>
		<div class="space-y-1.5">
			<label for="signup-email" class="block text-xs tracking-wider text-muted uppercase">
				Email address
			</label>
			<input
				id="signup-email"
				name="email"
				type="email"
				required
				autocomplete="email"
				bind:value={email}
				aria-invalid={fieldError('email') ? 'true' : undefined}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
			/>
			{#if fieldError('email')}
				<p class="text-xs text-terracotta-deep">{fieldError('email')}</p>
			{/if}
		</div>

		<input type="hidden" name="full_name" value={fullName} />
		<TurnstileField siteKey={data.turnstileSiteKey} {resetCounter} />

		<button
			type="submit"
			disabled={submitting}
			class="inline-flex min-h-11 w-full items-center justify-center rounded-sm border border-ink px-5 text-sm font-medium text-ink transition-colors duration-200 hover:bg-ink hover:text-ivory disabled:opacity-60"
		>
			Send verification code
		</button>
	</form>

	<form method="POST" action="?/signup" {@attach enhance(handleSubmit)} class="mt-8 space-y-5">
		<h2 class="font-serif text-base">Step 2: Complete registration</h2>
		<input type="hidden" name="email" value={email} />

		<div class="space-y-1.5">
			<label for="signup-otp" class="block text-xs tracking-wider text-muted uppercase">
				6-digit verification code
			</label>
			<input
				id="signup-otp"
				name="otp_code"
				type="text"
				required
				inputmode="numeric"
				maxlength="6"
				autocomplete="one-time-code"
				aria-invalid={fieldError('otp_code') ? 'true' : undefined}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm tracking-[0.25em] text-ink focus:border-ink focus:outline-none"
			/>
			{#if fieldError('otp_code')}
				<p class="text-xs text-terracotta-deep">{fieldError('otp_code')}</p>
			{/if}
		</div>

		<div class="space-y-1.5">
			<label for="signup-name" class="block text-xs tracking-wider text-muted uppercase">
				Full name
			</label>
			<input
				id="signup-name"
				name="full_name"
				type="text"
				required
				autocomplete="name"
				bind:value={fullName}
				aria-invalid={fieldError('full_name') ? 'true' : undefined}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
			/>
			{#if fieldError('full_name')}
				<p class="text-xs text-terracotta-deep">{fieldError('full_name')}</p>
			{/if}
		</div>

		<div class="space-y-1.5">
			<label for="signup-password" class="block text-xs tracking-wider text-muted uppercase">
				Password (minimum 8 characters)
			</label>
			<input
				id="signup-password"
				name="password"
				type="password"
				required
				minlength="8"
				autocomplete="new-password"
				aria-invalid={fieldError('password') ? 'true' : undefined}
				class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
			/>
			{#if fieldError('password')}
				<p class="text-xs text-terracotta-deep">{fieldError('password')}</p>
			{/if}
		</div>

		<TurnstileField siteKey={data.turnstileSiteKey} {resetCounter} />

		<button
			type="submit"
			disabled={submitting}
			class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory transition-colors duration-200 hover:bg-terracotta-deep disabled:opacity-60"
		>
			{submitting ? 'Creating account...' : 'Create account'}
		</button>
	</form>

	<p class="mt-8 border-t border-stone pt-6 text-sm text-muted">
		Already registered?
		<a
			href={resolve('/(account)/login')}
			class="ml-1 inline-flex min-h-11 items-center text-ink underline underline-offset-4 hover:text-terracotta-deep"
		>
			Sign in
		</a>
	</p>
</section>
