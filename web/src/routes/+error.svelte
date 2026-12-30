<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { formatPageTitle } from '#lib/utils/format.ts';
</script>

<svelte:head>
	<title>{formatPageTitle('Page Error')}</title>
</svelte:head>

<section class="mx-auto flex max-w-3xl flex-col items-start gap-6 px-6 py-20 sm:px-8">
	<p class="text-xs tracking-[0.2em] text-muted uppercase">Error {page.status}</p>
	<h1 class="font-serif text-3xl leading-tight sm:text-4xl">
		{page.error?.message ?? 'Something unexpected occurred.'}
	</h1>
	<a
		href={resolve('/(shop)')}
		class="inline-flex min-h-11 items-center rounded-sm border border-ink px-5 text-sm tracking-wide transition-colors duration-200 hover:bg-ink hover:text-ivory"
	>
		Return home
	</a>
</section>
