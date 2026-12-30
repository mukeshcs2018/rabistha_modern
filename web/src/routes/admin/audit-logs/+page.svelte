<script lang="ts">
	import { resolve } from '$app/paths';
	import { formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data }: PageProps = $props();
</script>

<svelte:head>
	<title>{formatPageTitle('Security Audit Log — Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="space-y-2">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Studio Admin</p>
		<h1 class="font-serif text-3xl tracking-tight">Security Audit Log</h1>
	</div>

	{#if !data.allowed}
		<div class="rounded-md border border-stone bg-linen/60 p-6 text-sm text-muted">
			Your current account role does not include <code>audit_log:read</code> permission.
		</div>
	{:else}
		<form
			method="GET"
			action={resolve('/admin/audit-logs')}
			class="flex flex-wrap items-end gap-4 rounded-md border border-stone bg-linen/50 p-5"
		>
			<div class="min-w-64 flex-1 space-y-1.5">
				<label for="audit-action" class="block text-xs tracking-wider text-muted uppercase">
					Filter by exact action
				</label>
				<input
					id="audit-action"
					name="action"
					type="text"
					value={data.filters.action}
					placeholder="e.g. admin.user_blocked or auth.login"
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				/>
			</div>
			<button
				type="submit"
				class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep"
			>
				Filter
			</button>
		</form>

		{#if data.loadError}
			<div
				role="alert"
				class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
			>
				{data.loadError}
			</div>
		{/if}

		{#if data.entries.length === 0}
			<p class="rounded-md border border-stone bg-linen/40 p-6 text-sm text-muted">
				No audit entries recorded for this filter.
			</p>
		{:else}
			<div class="overflow-x-auto rounded-md border border-stone bg-ivory">
				<table class="w-full border-collapse text-left text-xs">
					<thead class="border-b border-stone bg-linen/60 tracking-wider text-muted uppercase">
						<tr>
							<th class="px-4 py-3">Time (IST)</th>
							<th class="px-4 py-3">Action</th>
							<th class="px-4 py-3">Actor</th>
							<th class="px-4 py-3">Resource</th>
							<th class="px-4 py-3">Details</th>
						</tr>
					</thead>
					<tbody class="divide-y divide-stone">
						{#each data.entries as entry (entry.id)}
							<tr class="align-top">
								<td class="px-4 py-3 whitespace-nowrap text-muted">
									{formatKolkataDateTime(entry.created_at)}
								</td>
								<td class="px-4 py-3 font-medium text-ink">{entry.action}</td>
								<td class="px-4 py-3 text-muted">
									{entry.actor_email ?? entry.actor_user_id ?? 'System'}
									{#if entry.actor_ip}
										<div class="text-[11px]">{entry.actor_ip}</div>
									{/if}
								</td>
								<td class="px-4 py-3 text-muted">
									{entry.resource_type}
									{#if entry.resource_id}
										<div class="text-[11px]">{entry.resource_id}</div>
									{/if}
								</td>
								<td class="px-4 py-3 text-muted">
									<code>{JSON.stringify(entry.metadata)}</code>
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			</div>

			{#if data.nextCursor}
				<form method="GET" action={resolve('/admin/audit-logs')} class="pt-2">
					{#if data.filters.action}
						<input type="hidden" name="action" value={data.filters.action} />
					{/if}
					<input type="hidden" name="cursor" value={data.nextCursor} />
					<button
						type="submit"
						class="inline-flex min-h-11 items-center rounded-sm border border-ink px-5 text-sm font-medium text-ink hover:bg-ink hover:text-ivory"
					>
						Next page
					</button>
				</form>
			{/if}
		{/if}
	{/if}
</section>
