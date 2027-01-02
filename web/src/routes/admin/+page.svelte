<script lang="ts">
	import { resolve } from '$app/paths';
	import { formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
	let canReadUsers = $derived(data.user.permissions.includes('users:read'));
	let canReadAudit = $derived(data.user.permissions.includes('audit_log:read'));
	let canReadOrders = $derived(data.user.permissions.includes('orders:read'));
	let canReadReturns = $derived(data.user.permissions.includes('returns:read'));
	let canReadCatalog = $derived(data.user.permissions.includes('catalog:read'));
	let canReadShipping = $derived(data.user.permissions.includes('shipping:read'));
	let canReadTax = $derived(data.user.permissions.includes('tax:read'));
</script>

<svelte:head>
	<title>{formatPageTitle('Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-14 sm:px-8">
	<div class="space-y-2">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Operations &amp; Security</p>
		<h1 class="font-serif text-3xl tracking-tight">Studio Admin</h1>
		<p class="text-sm text-muted">
			Signed in as {data.user.full_name} ({data.user.email}) with roles:
			<span class="font-medium text-ink">{data.user.roles.join(', ')}</span>.
		</p>
	</div>

	<div class="grid gap-6 sm:grid-cols-2">
		{#if canReadOrders}
			<a
				href={resolve('/admin/orders')}
				class="block rounded-md border border-stone bg-linen/50 p-6 transition-colors duration-200 hover:border-ink"
			>
				<h2 class="font-serif text-lg text-ink">Orders, Fulfilment &amp; Refunds</h2>
				<p class="mt-2 text-sm text-muted">
					Manage paid orders, shipment tracking, cancellations with restock decisions, full/partial
					Razorpay refunds, GST credit notes, and webhook retries.
				</p>
			</a>
		{/if}
		{#if canReadReturns}
			<a
				href={resolve('/admin/returns')}
				class="block rounded-md border border-stone bg-linen/50 p-6 transition-colors duration-200 hover:border-ink"
			>
				<h2 class="font-serif text-lg text-ink">Customer Returns &amp; Quality Review</h2>
				<p class="mt-2 text-sm text-muted">
					Inspect private photo evidence for defective or torn garments, adjust the return window,
					approve refunds with Credit Notes, or reject with reasons.
				</p>
			</a>
		{/if}

		{#if canReadCatalog}
			<a
				href={resolve('/admin/catalog')}
				class="block rounded-md border border-stone bg-linen/50 p-6 transition-colors duration-200 hover:border-ink"
			>
				<h2 class="font-serif text-lg text-ink">Catalog &amp; Pricing</h2>
				<p class="mt-2 text-sm text-muted">
					Manage collections, product drafts, colour &amp; size variants, GST-safe pricing, and
					legal disclosures before publishing.
				</p>
			</a>
		{/if}

		{#if canReadShipping}
			<a
				href={resolve('/admin/shipping')}
				class="block rounded-md border border-stone bg-linen/50 p-6 transition-colors duration-200 hover:border-ink"
			>
				<h2 class="font-serif text-lg text-ink">Shipping Zones &amp; Pincodes</h2>
				<p class="mt-2 text-sm text-muted">
					Configure dispatch pincode, free-shipping threshold, courier weight slabs, blocked
					pincodes, and bulk serviceability imports.
				</p>
			</a>
		{/if}

		{#if canReadTax}
			<a
				href={resolve('/admin/tax')}
				class="block rounded-md border border-stone bg-linen/50 p-6 transition-colors duration-200 hover:border-ink"
			>
				<h2 class="font-serif text-lg text-ink">GST Tax &amp; Legal Profile</h2>
				<p class="mt-2 text-sm text-muted">
					Configure legal entity details, GSTIN, place of supply, effective-dated 5%/18% garment
					slabs, and CA rules for shipping &amp; custom tailoring.
				</p>
			</a>
		{/if}

		{#if canReadUsers}
			<a
				href={resolve('/admin/users')}
				class="block rounded-md border border-stone bg-linen/50 p-6 transition-colors duration-200 hover:border-ink"
			>
				<h2 class="font-serif text-lg text-ink">Users &amp; Roles</h2>
				<p class="mt-2 text-sm text-muted">
					Inspect customer and staff accounts, block compromised accounts, and assign RBAC roles.
				</p>
			</a>
		{/if}

		{#if canReadAudit}
			<a
				href={resolve('/admin/audit-logs')}
				class="block rounded-md border border-stone bg-linen/50 p-6 transition-colors duration-200 hover:border-ink"
			>
				<h2 class="font-serif text-lg text-ink">Security Audit Log</h2>
				<p class="mt-2 text-sm text-muted">
					Review login, signup, session revocation, block, role, and address change events in IST.
				</p>
			</a>
		{/if}
	</div>

	<div class="rounded-md border border-stone bg-ivory p-6">
		<h2 class="font-serif text-lg">Granted Permissions</h2>
		<div class="mt-4 flex flex-wrap gap-2">
			{#each data.user.permissions as perm (perm)}
				<span class="rounded-sm border border-stone bg-linen/60 px-2.5 py-1 text-xs text-ink">
					{perm}
				</span>
			{/each}
		</div>
	</div>
</section>
