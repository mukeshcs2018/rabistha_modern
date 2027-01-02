<script lang="ts">
	import '../app.css';
	import { resolve } from '$app/paths';
	import favicon from '#lib/assets/favicon.svg';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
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
	<header class="border-b border-stone print:hidden">
		<div class="mx-auto flex max-w-6xl items-center justify-between gap-4 px-6 py-4 sm:px-8">
			<a
				href={resolve('/(shop)')}
				class="inline-flex min-h-11 items-center font-serif text-xl tracking-[0.14em] uppercase"
			>
				Rabistha
			</a>
			<nav aria-label="Primary" class="flex items-center gap-4 sm:gap-6">
				<span class="hidden text-xs tracking-[0.18em] text-muted uppercase md:inline">
					Studio &amp; Atelier
				</span>
				<a
					href={resolve('/(account)/account/wishlist')}
					class="inline-flex min-h-11 items-center text-xs tracking-[0.16em] text-ink uppercase underline-offset-4 hover:text-terracotta-deep hover:underline"
				>
					Wishlist
				</a>
				<a
					href={resolve('/(shop)/cart')}
					class="inline-flex min-h-11 items-center gap-1.5 text-xs tracking-[0.16em] text-ink uppercase underline-offset-4 hover:text-terracotta-deep hover:underline"
				>
					<span>Bag</span>
					{#if data.bagCount > 0}
						<span
							class="inline-flex min-w-5 items-center justify-center rounded-full bg-ink px-1.5 py-0.5 text-[11px] font-medium text-ivory"
						>
							{data.bagCount}
						</span>
					{/if}
				</a>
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

	<footer class="border-t border-stone print:hidden">
		<div
			class="mx-auto flex max-w-5xl flex-col gap-2 px-6 py-6 text-xs text-muted sm:flex-row sm:items-center sm:justify-between sm:px-8"
		>
			<p>Rabistha &mdash; Handcrafted embroidery, natural linen &amp; fine cotton.</p>
			<p>India</p>
		</div>
	</footer>
</div>
