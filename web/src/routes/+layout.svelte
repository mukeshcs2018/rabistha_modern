<script lang="ts">
	import '../app.css';
	import { resolve } from '$app/paths';
	import favicon from '#lib/assets/favicon.svg';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
</script>

<svelte:head>
	<link rel="icon" href={favicon} />
</svelte:head>

<a
	href="#main-content"
	class="sr-only focus:not-sr-only focus:fixed focus:top-4 focus:left-4 focus:z-50 focus:rounded-sm focus:bg-ink focus:px-4 focus:py-3 focus:text-sm focus:text-ivory"
>
	Skip to content
</a>

<div class="flex min-h-dvh flex-col bg-ivory text-ink">
	<header class="border-b border-stone">
		<div class="mx-auto flex max-w-5xl items-center justify-between px-6 py-5 sm:px-8">
			<a
				href={resolve('/(shop)')}
				class="inline-flex min-h-11 items-center font-serif text-xl tracking-[0.14em] uppercase"
			>
				Rabistha
			</a>
			<nav aria-label="Primary" class="flex items-center gap-6">
				<span class="hidden text-xs tracking-[0.18em] text-muted uppercase sm:inline">
					Studio &amp; Atelier
				</span>
				<a
					href={resolve('/(account)/account')}
					class="inline-flex min-h-11 items-center text-xs tracking-[0.16em] text-ink uppercase underline-offset-4 hover:text-terracotta-deep hover:underline"
				>
					Account
				</a>
			</nav>
		</div>
	</header>

	<main id="main-content" class="flex-1">
		{@render children()}
	</main>

	<footer class="border-t border-stone">
		<div
			class="mx-auto flex max-w-5xl flex-col gap-2 px-6 py-6 text-xs text-muted sm:flex-row sm:items-center sm:justify-between sm:px-8"
		>
			<p>Rabistha &mdash; Handcrafted embroidery, natural linen &amp; fine cotton.</p>
			<p>India</p>
		</div>
	</footer>
</div>
