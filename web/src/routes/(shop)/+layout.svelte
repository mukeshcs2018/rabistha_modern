<script lang="ts">
	import { page } from '$app/state';
	import { resolve } from '$app/paths';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();
</script>

<nav aria-label="Shop collections" class="border-b border-stone bg-linen/50">
	{#if data.categories.length > 0}
		<div
			class="mx-auto flex max-w-6xl items-center gap-6 overflow-x-auto px-6 py-1 text-xs tracking-wider uppercase sm:px-8"
		>
			<a
				href={resolve('/(shop)')}
				aria-current={page.url.pathname === '/' ? 'page' : undefined}
				class={`inline-flex min-h-11 shrink-0 items-center transition-colors duration-150 hover:text-ink ${
					page.url.pathname === '/' ? 'font-medium text-ink' : 'text-muted'
				}`}
			>
				Atelier Home
			</a>

			{#each data.categories as cat (cat.id)}
				<a
					href={resolve('/(shop)/collections/[slug]', { slug: cat.slug })}
					aria-current={page.url.pathname === `/collections/${cat.slug}` ? 'page' : undefined}
					class={`inline-flex min-h-11 shrink-0 items-center transition-colors duration-150 hover:text-ink ${
						page.url.pathname === `/collections/${cat.slug}` ? 'font-medium text-ink' : 'text-muted'
					}`}
				>
					{cat.name}
				</a>
			{/each}
		</div>
	{/if}
</nav>

{@render children()}
