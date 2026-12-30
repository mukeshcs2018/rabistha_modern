<script lang="ts">
	import { enhance, type SubmitFunction } from '$app/forms';
	import { resolve } from '$app/paths';
	import TurnstileField from '#lib/components/ui/TurnstileField.svelte';
	import { formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();

	function parseMode(raw: string | undefined): 'password' | 'otp' | 'reset' {
		return raw === 'otp' || raw === 'reset' ? raw : 'password';
	}

	let activeMode = $derived(parseMode(form?.mode));
	let userSelectedMode = $state<'password' | 'otp' | 'reset' | null>(null);
	let mode = $derived(userSelectedMode ?? activeMode);

	let email = $derived(form?.email ?? '');
	let showTotpField = $state(false);
	let submitting = $state(false);
	let resetCounter = $state(0);

	function selectMode(next: 'password' | 'otp' | 'reset') {
		userSelectedMode = next;
	}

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
			userSelectedMode = null;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Sign in')}</title>
</svelte:head>

<section class="mx-auto max-w-md px-6 py-16 sm:px-8">
	<div class="space-y-3">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Account</p>
		<h1 class="font-serif text-3xl tracking-tight">Sign in to Rabistha</h1>
		<p class="text-sm leading-relaxed text-muted">
			Access your profile, saved pieces, and order history.
		</p>
	</div>

	<div class="mt-8 grid grid-cols-3 gap-2 rounded-md border border-stone bg-linen/60 p-1">
		<button
			type="button"
			onclick={() => selectMode('password')}
			class="min-h-11 rounded-sm px-3 text-xs font-medium tracking-wide transition-colors {mode ===
			'password'
				? 'bg-ink text-ivory'
				: 'text-muted hover:text-ink'}"
		>
			Password
		</button>
		<button
			type="button"
			onclick={() => selectMode('otp')}
			class="min-h-11 rounded-sm px-3 text-xs font-medium tracking-wide transition-colors {mode ===
			'otp'
				? 'bg-ink text-ivory'
				: 'text-muted hover:text-ink'}"
		>
			Email code
		</button>
		<button
			type="button"
			onclick={() => selectMode('reset')}
			class="min-h-11 rounded-sm px-3 text-xs font-medium tracking-wide transition-colors {mode ===
			'reset'
				? 'bg-ink text-ivory'
				: 'text-muted hover:text-ink'}"
		>
			Reset
		</button>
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

	{#if mode === 'password'}
		<form
			method="POST"
			action="?/loginPassword"
			{@attach enhance(handleSubmit)}
			class="mt-8 space-y-5"
		>
			<div class="space-y-1.5">
				<label for="login-email" class="block text-xs tracking-wider text-muted uppercase">
					Email address
				</label>
				<input
					id="login-email"
					name="email"
					type="email"
					required
					autocomplete="email"
					value={email}
					aria-invalid={fieldError('email') ? 'true' : undefined}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink placeholder:text-muted/60 focus:border-ink focus:outline-none"
				/>
				{#if fieldError('email')}
					<p class="text-xs text-terracotta-deep">{fieldError('email')}</p>
				{/if}
			</div>

			<div class="space-y-1.5">
				<label for="login-password" class="block text-xs tracking-wider text-muted uppercase">
					Password
				</label>
				<input
					id="login-password"
					name="password"
					type="password"
					required
					autocomplete="current-password"
					aria-invalid={fieldError('password') ? 'true' : undefined}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
				/>
				{#if fieldError('password')}
					<p class="text-xs text-terracotta-deep">{fieldError('password')}</p>
				{/if}
			</div>

			<div>
				<button
					type="button"
					onclick={() => {
						showTotpField = !showTotpField;
					}}
					class="min-h-11 text-xs tracking-wide text-muted underline underline-offset-4 hover:text-ink"
				>
					{showTotpField ? 'Hide authenticator code' : 'Signing in as an administrator with 2FA?'}
				</button>
			</div>

			{#if showTotpField}
				<div class="space-y-1.5">
					<label for="login-totp" class="block text-xs tracking-wider text-muted uppercase">
						6-digit authenticator code
					</label>
					<input
						id="login-totp"
						name="totp_code"
						type="text"
						inputmode="numeric"
						maxlength="6"
						autocomplete="one-time-code"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm tracking-[0.2em] text-ink focus:border-ink focus:outline-none"
					/>
				</div>
			{/if}

			<TurnstileField siteKey={data.turnstileSiteKey} {resetCounter} />

			<button
				type="submit"
				disabled={submitting}
				class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-5 text-sm font-medium tracking-wide text-ivory transition-colors duration-200 hover:bg-terracotta-deep disabled:opacity-60"
			>
				{submitting ? 'Signing in...' : 'Sign in'}
			</button>
		</form>
	{:else if mode === 'otp'}
		<div class="mt-8 space-y-6">
			<form
				method="POST"
				action="?/requestLoginOtp"
				{@attach enhance(handleSubmit)}
				class="space-y-4 rounded-md border border-stone bg-linen/50 p-5"
			>
				<div class="space-y-1.5">
					<label for="otp-req-email" class="block text-xs tracking-wider text-muted uppercase">
						1. Request a 6-digit login code
					</label>
					<input
						id="otp-req-email"
						name="email"
						type="email"
						required
						autocomplete="email"
						bind:value={email}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>
				<TurnstileField siteKey={data.turnstileSiteKey} {resetCounter} />
				<button
					type="submit"
					disabled={submitting}
					class="inline-flex min-h-11 w-full items-center justify-center rounded-sm border border-ink px-5 text-sm font-medium text-ink transition-colors duration-200 hover:bg-ink hover:text-ivory disabled:opacity-60"
				>
					Send verification code
				</button>
			</form>

			<form method="POST" action="?/loginOtp" {@attach enhance(handleSubmit)} class="space-y-4">
				<input type="hidden" name="email" value={email} />
				<div class="space-y-1.5">
					<label for="otp-code" class="block text-xs tracking-wider text-muted uppercase">
						2. Enter verification code
					</label>
					<input
						id="otp-code"
						name="otp_code"
						type="text"
						required
						inputmode="numeric"
						maxlength="6"
						autocomplete="one-time-code"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm tracking-[0.25em] text-ink focus:border-ink focus:outline-none"
					/>
				</div>
				<TurnstileField siteKey={data.turnstileSiteKey} {resetCounter} />
				<button
					type="submit"
					disabled={submitting}
					class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory transition-colors duration-200 hover:bg-terracotta-deep disabled:opacity-60"
				>
					Sign in with code
				</button>
			</form>
		</div>
	{:else}
		<div class="mt-8 space-y-6">
			<form
				method="POST"
				action="?/requestResetOtp"
				{@attach enhance(handleSubmit)}
				class="space-y-4 rounded-md border border-stone bg-linen/50 p-5"
			>
				<div class="space-y-1.5">
					<label for="reset-req-email" class="block text-xs tracking-wider text-muted uppercase">
						1. Request a password reset code
					</label>
					<input
						id="reset-req-email"
						name="email"
						type="email"
						required
						autocomplete="email"
						bind:value={email}
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>
				<TurnstileField siteKey={data.turnstileSiteKey} {resetCounter} />
				<button
					type="submit"
					disabled={submitting}
					class="inline-flex min-h-11 w-full items-center justify-center rounded-sm border border-ink px-5 text-sm font-medium text-ink transition-colors duration-200 hover:bg-ink hover:text-ivory disabled:opacity-60"
				>
					Send reset code
				</button>
			</form>

			<form method="POST" action="?/confirmReset" {@attach enhance(handleSubmit)} class="space-y-4">
				<input type="hidden" name="email" value={email} />
				<div class="space-y-1.5">
					<label for="reset-otp-code" class="block text-xs tracking-wider text-muted uppercase">
						2. Verification code
					</label>
					<input
						id="reset-otp-code"
						name="otp_code"
						type="text"
						required
						inputmode="numeric"
						maxlength="6"
						autocomplete="one-time-code"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm tracking-[0.25em] text-ink focus:border-ink focus:outline-none"
					/>
				</div>
				<div class="space-y-1.5">
					<label for="reset-new-pw" class="block text-xs tracking-wider text-muted uppercase">
						New password (minimum 8 characters)
					</label>
					<input
						id="reset-new-pw"
						name="new_password"
						type="password"
						required
						minlength="8"
						autocomplete="new-password"
						class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3.5 text-sm text-ink focus:border-ink focus:outline-none"
					/>
				</div>
				<TurnstileField siteKey={data.turnstileSiteKey} {resetCounter} />
				<button
					type="submit"
					disabled={submitting}
					class="inline-flex min-h-11 w-full items-center justify-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory transition-colors duration-200 hover:bg-terracotta-deep disabled:opacity-60"
				>
					Update password
				</button>
			</form>
		</div>
	{/if}

	<p class="mt-8 border-t border-stone pt-6 text-sm text-muted">
		New to Rabistha?
		<a
			href={resolve('/(account)/signup')}
			class="ml-1 inline-flex min-h-11 items-center text-ink underline underline-offset-4 hover:text-terracotta-deep"
		>
			Create an account
		</a>
	</p>
</section>
