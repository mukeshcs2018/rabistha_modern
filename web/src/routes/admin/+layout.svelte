<script lang="ts">
	import { resolve } from '$app/paths';
	import type { LayoutProps } from './$types';

	let { data, children }: LayoutProps = $props();

	let canReadUsers = $derived(data.user.permissions.includes('users:read'));
	let canReadAudit = $derived(data.user.permissions.includes('audit_log:read'));
	let canReadOrders = $derived(data.user.permissions.includes('orders:read'));
	let canReadReturns = $derived(data.user.permissions.includes('returns:read'));
	let canReadCatalog = $derived(data.user.permissions.includes('catalog:read'));
	let canReadShipping = $derived(data.user.permissions.includes('shipping:read'));
	let canReadTax = $derived(data.user.permissions.includes('tax:read'));
</script>

<svelte:head>
	<meta name="robots" content="noindex" />
</svelte:head>

<div class="border-b border-stone bg-linen/60 print:hidden">
	<div
		class="mx-auto flex max-w-5xl flex-wrap items-center justify-between gap-4 px-6 py-3 sm:px-8"
	>
		<div class="flex flex-wrap items-center gap-4 text-xs tracking-wider uppercase">
			<a
				href={resolve('/admin')}
				class="inline-flex min-h-11 items-center font-medium text-ink hover:text-terracotta-deep"
			>
				Studio Admin
			</a>
			{#if canReadOrders}
				<a
					href={resolve('/admin/orders')}
					class="inline-flex min-h-11 items-center text-muted hover:text-ink"
				>
					Orders &amp; Refunds
				</a>
			{/if}
			{#if canReadReturns}
				<a
					href={resolve('/admin/returns')}
					class="inline-flex min-h-11 items-center text-muted hover:text-ink"
				>
					Returns
				</a>
			{/if}
			{#if canReadCatalog}
				<a
					href={resolve('/admin/catalog')}
					class="inline-flex min-h-11 items-center text-muted hover:text-ink"
				>
					Catalog
				</a>
			{/if}
			{#if canReadShipping}
				<a
					href={resolve('/admin/shipping')}
					class="inline-flex min-h-11 items-center text-muted hover:text-ink"
				>
					Shipping
				</a>
			{/if}
			{#if canReadTax}
				<a
					href={resolve('/admin/tax')}
					class="inline-flex min-h-11 items-center text-muted hover:text-ink"
				>
					GST &amp; Tax
				</a>
			{/if}
			{#if canReadUsers}
				<a
					href={resolve('/admin/users')}
					class="inline-flex min-h-11 items-center text-muted hover:text-ink"
				>
					Users &amp; Roles
				</a>
			{/if}
			{#if canReadAudit}
				<a
					href={resolve('/admin/audit-logs')}
					class="inline-flex min-h-11 items-center text-muted hover:text-ink"
				>
					Audit Log
				</a>
			{/if}
		</div>
		<a
			href={resolve('/(account)/account')}
			class="inline-flex min-h-11 items-center text-xs tracking-wider text-muted uppercase hover:text-ink"
		>
			My Account
		</a>
	</div>
</div>

{@render children()}
