<script lang="ts">
	import { formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
</script>

<svelte:head>
	<title>{formatPageTitle('My Account')}</title>
</svelte:head>

<section class="mx-auto max-w-3xl px-6 py-16 sm:px-8">
	<div class="flex flex-col gap-6 sm:flex-row sm:items-end sm:justify-between">
		<div class="space-y-2">
			<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Account</p>
			<h1 class="font-serif text-3xl tracking-tight">{data.user.full_name}</h1>
			<p class="text-sm text-muted">{data.user.email}</p>
		</div>

		<form method="POST" action="?/logout">
			<button
				type="submit"
				class="inline-flex min-h-11 items-center justify-center rounded-sm border border-ink px-5 text-sm font-medium text-ink transition-colors duration-200 hover:bg-ink hover:text-ivory"
			>
				Sign out
			</button>
		</form>
	</div>

	{#if form && 'message' in form && form.message}
		<div
			role="alert"
			class="mt-6 rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
		>
			{form.message}
		</div>
	{/if}

	<div class="mt-10 rounded-md border border-stone bg-linen/60 p-6">
		<h2 class="font-serif text-lg">Profile &amp; Access</h2>
		<dl class="mt-5 grid gap-4 text-sm sm:grid-cols-2">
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
	</div>
</section>
