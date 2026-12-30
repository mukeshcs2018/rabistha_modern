<script lang="ts">
	import type { SubmitFunction } from '$app/forms';
	import { enhance } from '$app/forms';
	import { resolve } from '$app/paths';
	import { formatKolkataDateTime, formatPageTitle } from '#lib/utils/format.ts';
	import type { PageProps } from './$types';

	let { data, form }: PageProps = $props();
	let submitting = $state(false);

	let canBlockUsers = $derived(data.user.permissions.includes('users:block'));
	let canManageRoles = $derived(data.user.permissions.includes('roles:manage'));

	const handleSubmit: SubmitFunction = () => {
		submitting = true;
		return async ({ update }) => {
			submitting = false;
			await update();
		};
	};
</script>

<svelte:head>
	<title>{formatPageTitle('Users & Roles — Studio Admin')}</title>
</svelte:head>

<section class="mx-auto max-w-5xl space-y-8 px-6 py-12 sm:px-8">
	<div class="space-y-2">
		<p class="text-xs tracking-[0.22em] text-terracotta uppercase">Studio Admin</p>
		<h1 class="font-serif text-3xl tracking-tight">Users &amp; Roles</h1>
		<p class="text-sm text-muted">
			Note: initial admin provisioning and TOTP enrollment run exclusively via the server CLI.
		</p>
	</div>

	{#if !data.allowed}
		<div class="rounded-md border border-stone bg-linen/60 p-6 text-sm text-muted">
			Your current account role does not include <code>users:read</code> permission.
		</div>
	{:else}
		<form
			method="GET"
			action={resolve('/admin/users')}
			class="grid gap-4 rounded-md border border-stone bg-linen/50 p-5 sm:grid-cols-[1.5fr_1fr_1fr_auto]"
		>
			<div class="space-y-1.5">
				<label for="filter-q" class="block text-xs tracking-wider text-muted uppercase">
					Search email or name
				</label>
				<input
					id="filter-q"
					name="q"
					type="search"
					value={data.filters.q}
					placeholder="asha@example.com"
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				/>
			</div>

			<div class="space-y-1.5">
				<label for="filter-role" class="block text-xs tracking-wider text-muted uppercase">
					Role
				</label>
				<select
					id="filter-role"
					name="role"
					value={data.filters.role}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				>
					<option value="">All roles</option>
					<option value="customer">customer</option>
					<option value="staff">staff</option>
					<option value="admin">admin</option>
				</select>
			</div>

			<div class="space-y-1.5">
				<label for="filter-blocked" class="block text-xs tracking-wider text-muted uppercase">
					Status
				</label>
				<select
					id="filter-blocked"
					name="is_blocked"
					value={data.filters.isBlocked}
					class="min-h-11 w-full rounded-sm border border-stone bg-ivory px-3 text-sm text-ink focus:border-ink focus:outline-none"
				>
					<option value="">All</option>
					<option value="false">Active only</option>
					<option value="true">Blocked only</option>
				</select>
			</div>

			<div class="flex items-end gap-2">
				<button
					type="submit"
					class="inline-flex min-h-11 items-center rounded-sm bg-ink px-5 text-sm font-medium text-ivory hover:bg-terracotta-deep"
				>
					Filter
				</button>
			</div>
		</form>

		{#if data.loadError}
			<div
				role="alert"
				class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
			>
				{data.loadError}
			</div>
		{/if}

		{#if form && 'message' in form && form.message}
			<div
				role="alert"
				class="rounded-sm border border-terracotta/40 bg-terracotta/10 px-4 py-3 text-sm text-terracotta-deep"
			>
				{form.message}
			</div>
		{/if}

		{#if form && 'successMessage' in form && form.successMessage}
			<div role="status" class="rounded-sm border border-stone bg-linen px-4 py-3 text-sm text-ink">
				{form.successMessage}
			</div>
		{/if}

		{#if data.users.length === 0}
			<p class="rounded-md border border-stone bg-linen/40 p-6 text-sm text-muted">
				No user accounts matched these filters.
			</p>
		{:else}
			<ul class="space-y-4">
				{#each data.users as account (account.id)}
					<li class="rounded-md border border-stone bg-ivory p-5">
						<div class="flex flex-col gap-3 sm:flex-row sm:items-start sm:justify-between">
							<div class="space-y-1">
								<div class="flex flex-wrap items-center gap-2">
									<span class="font-medium text-ink">
										{account.full_name || '(No name set)'}
									</span>
									<span class="text-xs text-muted">&bull; {account.email}</span>
									{#if account.blocked_at}
										<span
											class="rounded-sm bg-terracotta/15 px-2 py-0.5 text-[11px] tracking-wider text-terracotta-deep uppercase"
										>
											Blocked
										</span>
									{:else}
										<span
											class="rounded-sm bg-linen px-2 py-0.5 text-[11px] tracking-wider text-ink uppercase"
										>
											Active
										</span>
									{/if}
									{#if account.totp_enabled}
										<span
											class="rounded-sm border border-stone px-2 py-0.5 text-[11px] tracking-wider text-muted uppercase"
										>
											TOTP 2FA
										</span>
									{/if}
								</div>
								<p class="text-xs text-muted">
									Joined {formatKolkataDateTime(account.created_at)} &bull; Roles:
									{account.roles.join(', ')}
								</p>
								{#if account.blocked_at}
									<p class="text-xs text-terracotta-deep">
										Blocked {formatKolkataDateTime(account.blocked_at)}: {account.blocked_reason}
									</p>
								{/if}
							</div>
						</div>

						{#if canBlockUsers || canManageRoles}
							<div class="mt-4 grid gap-4 border-t border-stone pt-4 lg:grid-cols-2">
								{#if canBlockUsers}
									{#if account.blocked_at}
										<form method="POST" action="?/unblockUser" {@attach enhance(handleSubmit)}>
											<input type="hidden" name="user_id" value={account.id} />
											<button
												type="submit"
												disabled={submitting}
												class="inline-flex min-h-11 items-center rounded-sm border border-ink px-4 text-xs font-medium text-ink hover:bg-ink hover:text-ivory"
											>
												Unblock user
											</button>
										</form>
									{:else}
										<form
											method="POST"
											action="?/blockUser"
											{@attach enhance(handleSubmit)}
											class="flex flex-wrap items-center gap-2"
										>
											<input type="hidden" name="user_id" value={account.id} />
											<input
												type="text"
												name="reason"
												required
												minlength="3"
												maxlength="250"
												placeholder="Reason for blocking"
												class="min-h-11 flex-1 rounded-sm border border-stone bg-ivory px-3 text-xs text-ink focus:border-ink focus:outline-none"
											/>
											<button
												type="submit"
												disabled={submitting}
												class="inline-flex min-h-11 items-center rounded-sm border border-terracotta/50 px-4 text-xs font-medium text-terracotta-deep hover:bg-terracotta/10"
											>
												Block
											</button>
										</form>
									{/if}
								{/if}

								{#if canManageRoles}
									<form
										method="POST"
										action="?/setRoles"
										{@attach enhance(handleSubmit)}
										class="flex flex-wrap items-center gap-3"
									>
										<input type="hidden" name="user_id" value={account.id} />
										{#each ['customer', 'staff', 'admin'] as roleOpt (roleOpt)}
											<label class="flex min-h-11 items-center gap-1.5 text-xs text-ink">
												<input
													type="checkbox"
													name="roles"
													value={roleOpt}
													checked={account.roles.includes(roleOpt)}
													class="size-4 accent-ink"
												/>
												<span>{roleOpt}</span>
											</label>
										{/each}
										<button
											type="submit"
											disabled={submitting}
											class="inline-flex min-h-11 items-center rounded-sm border border-stone px-3.5 text-xs font-medium text-ink hover:border-ink"
										>
											Save roles
										</button>
									</form>
								{/if}
							</div>
						{/if}
					</li>
				{/each}
			</ul>

			{#if data.nextCursor}
				<form method="GET" action={resolve('/admin/users')} class="pt-2">
					{#if data.filters.q}
						<input type="hidden" name="q" value={data.filters.q} />
					{/if}
					{#if data.filters.role}
						<input type="hidden" name="role" value={data.filters.role} />
					{/if}
					{#if data.filters.isBlocked}
						<input type="hidden" name="is_blocked" value={data.filters.isBlocked} />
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
