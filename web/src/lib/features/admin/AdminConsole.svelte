<script lang="ts">
	import { onMount } from 'svelte';
	import type {
		AdminProvider,
		AdminRoleInfo,
		AdminUser,
		AuditLogEntry,
		MaintenanceState,
		StaffMember,
		StorageConfig,
		WorkspaceRole,
	} from '$proto/admin_pb.ts';
	import { api } from '#lib/api/services.ts';
	import { Task } from '#lib/api/task.svelte.ts';
	import { APP_NAME } from '#lib/app.ts';
	import { useI18n } from '#lib/i18n/index.ts';
	import Actions from '#lib/ui/blocks/Actions.svelte';
	import Card from '#lib/ui/blocks/Card.svelte';
	import Empty from '#lib/ui/blocks/Empty.svelte';
	import Notice from '#lib/ui/blocks/Notice.svelte';
	import Row from '#lib/ui/blocks/Row.svelte';
	import Badge from '#lib/ui/primitives/Badge.svelte';
	import Button from '#lib/ui/primitives/Button.svelte';
	import Choice from '#lib/ui/primitives/Choice.svelte';
	import Field from '#lib/ui/primitives/Field.svelte';
	import Search from '#lib/ui/primitives/Search.svelte';
	import Page from '#lib/ui/shells/Page.svelte';
	import Screen from '#lib/ui/shells/Screen.svelte';
	import Toast from '#lib/ui/shells/Toast.svelte';
	import {
		ADMIN_ROLES,
		WORKSPACE_PERMISSIONS,
		parseConfigJson,
		type AdminProfile,
		type AdminRole,
		type WorkspacePermission,
	} from './api.ts';

	type Section = 'providers' | 'maintenance' | 'storage' | 'users' | 'staff' | 'workspaceRoles' | 'audit';

	let { me }: { me: AdminProfile } = $props();
	const i18n = useI18n();
	const words = $derived(i18n.words.admin);
	const task = new Task<string>();
	const perms = $derived(new Set(me.permissions));

	let section = $state<Section>('providers');
	let toast = $state<string | null>(null);

	// Auth providers state
	let providers = $state<AdminProvider[]>([]);
	let editingProvider = $state<string | null>(null);
	let providerClientId = $state('');
	let providerClientSecret = $state('');
	let providerWebsiteUrl = $state('');

	// Maintenance state
	let maintenance = $state<Pick<MaintenanceState, 'enabled' | 'message' | 'allowAdmins'>>({
		enabled: false,
		message: '',
		allowAdmins: true,
	});

	// Storage state
	let storage = $state<Pick<StorageConfig, 'enabled' | 'endpoint' | 'region' | 'bucket' | 'accessKey' | 'hasSecretKey' | 'largestFile' | 'largestWorkspace'>>({
		enabled: false,
		endpoint: '',
		region: 'us-east-1',
		bucket: '',
		accessKey: '',
		hasSecretKey: false,
		largestFile: BigInt(25 * 1024 * 1024),
		largestWorkspace: BigInt(500 * 1024 * 1024),
	});
	let storageSecretKey = $state('');
	let storageLargestFile = $state('');
	let storageLargestWorkspace = $state('');

	// Users state
	let users = $state<AdminUser[]>([]);
	let userQuery = $state('');

	// Staff & Admin roles state
	let staff = $state<StaffMember[]>([]);
	let adminRoles = $state<AdminRoleInfo[]>([]);
	let assignUserId = $state('');
	let assignRole = $state<AdminRole>('support');

	// Workspace RBAC state
	let workspaceRoles = $state<WorkspaceRole[]>([]);

	// Audit logs state
	let auditLogs = $state<AuditLogEntry[]>([]);

	const sections = $derived(
		(
			[
				{ value: 'providers' as Section, text: words.sections.providers, allow: perms.has('auth_config') },
				{ value: 'maintenance' as Section, text: words.sections.maintenance, allow: perms.has('maintenance') },
				{ value: 'storage' as Section, text: words.sections.storage, allow: perms.has('storage_config') },
				{ value: 'users' as Section, text: words.sections.users, allow: perms.has('users_read') },
				{ value: 'staff' as Section, text: words.sections.staff, allow: perms.has('staff_read') },
				{ value: 'workspaceRoles' as Section, text: words.sections.workspaceRoles, allow: perms.has('workspace_roles') },
				{ value: 'audit' as Section, text: words.sections.audit, allow: perms.has('audit_read') },
			] as const
		).filter((item) => item.allow),
	);

	function notifySaved() {
		toast = words.saved;
	}

	async function loadSection(target: Section) {
		task.forget();
		await task.run(`load:${target}`, async () => {
			if (target === 'providers') {
				providers = (await api.admin.listProviders({})).providers;
			} else if (target === 'maintenance') {
				const m = await api.admin.getMaintenance({});
				maintenance = { enabled: m.enabled, message: m.message, allowAdmins: m.allowAdmins };
			} else if (target === 'storage') {
				const s = await api.admin.getStorage({});
				storage = {
					enabled: s.enabled,
					endpoint: s.endpoint,
					region: s.region,
					bucket: s.bucket,
					accessKey: s.accessKey,
					hasSecretKey: s.hasSecretKey,
					largestFile: s.largestFile,
					largestWorkspace: s.largestWorkspace,
				};
				storageSecretKey = '';
				storageLargestFile = String(s.largestFile);
				storageLargestWorkspace = String(s.largestWorkspace);
			} else if (target === 'users') {
				const q = userQuery.trim();
				users = (await api.admin.listUsers({ query: q || undefined, limit: 50n, offset: 0n })).users;
			} else if (target === 'staff') {
				const [s, r] = await Promise.all([api.admin.listStaff({}), api.admin.listAdminRoles({})]);
				staff = s.staff;
				adminRoles = r.roles;
			} else if (target === 'workspaceRoles') {
				workspaceRoles = (await api.admin.listWorkspaceRoles({})).roles;
			} else if (target === 'audit') {
				auditLogs = (await api.admin.listAuditLogs({ limit: 50n, offset: 0n })).logs;
			}
		});
	}

	onMount(() => {
		const first = sections[0]?.value;
		if (first) {
			section = first;
			void loadSection(first);
		}
	});

	function selectSection(next: Section) {
		section = next;
		editingProvider = null;
		void loadSection(next);
	}

	function openProviderConfig(provider: AdminProvider) {
		editingProvider = provider.id;
		const cfg = parseConfigJson(provider.configJson);
		providerClientId = typeof cfg.client_id === 'string' ? cfg.client_id : '';
		providerClientSecret = '';
		providerWebsiteUrl = typeof cfg.website_url === 'string' ? cfg.website_url : '';
	}

	async function toggleProvider(provider: AdminProvider, enabled: boolean) {
		await task.run(`provider:${provider.id}`, async () => {
			const updated = await api.admin.updateProvider({ id: provider.id, enabled });
			providers = providers.map((p) => (p.id === updated.id ? updated : p));
			notifySaved();
		});
	}

	async function saveProviderConfig(provider: AdminProvider) {
		const config: Record<string, unknown> = {
			client_id: providerClientId.trim(),
			website_url: providerWebsiteUrl.trim(),
		};
		if (providerClientSecret.trim()) config.client_secret = providerClientSecret.trim();
		await task.run(`provider-cfg:${provider.id}`, async () => {
			const updated = await api.admin.updateProvider({
				id: provider.id,
				enabled: provider.enabled,
				configJson: JSON.stringify(config),
			});
			providers = providers.map((p) => (p.id === updated.id ? updated : p));
			editingProvider = null;
			notifySaved();
		});
	}

	async function saveMaintenance() {
		await task.run('maintenance', async () => {
			const m = await api.admin.setMaintenance(maintenance);
			maintenance = { enabled: m.enabled, message: m.message, allowAdmins: m.allowAdmins };
			notifySaved();
		});
	}

	async function saveStorage() {
		const largestFile = Number(storageLargestFile);
		const largestWorkspace = Number(storageLargestWorkspace);
		await task.run('storage', async () => {
			const s = await api.admin.setStorage({
				enabled: storage.enabled,
				endpoint: storage.endpoint.trim(),
				region: storage.region.trim(),
				bucket: storage.bucket.trim(),
				accessKey: storage.accessKey.trim(),
				secretKey: storageSecretKey.trim() || undefined,
				largestFile: Number.isFinite(largestFile) && largestFile > 0 ? BigInt(Math.floor(largestFile)) : undefined,
				largestWorkspace:
					Number.isFinite(largestWorkspace) && largestWorkspace > 0 ? BigInt(Math.floor(largestWorkspace)) : undefined,
			});
			storage = {
				enabled: s.enabled,
				endpoint: s.endpoint,
				region: s.region,
				bucket: s.bucket,
				accessKey: s.accessKey,
				hasSecretKey: s.hasSecretKey,
				largestFile: s.largestFile,
				largestWorkspace: s.largestWorkspace,
			};
			storageSecretKey = '';
			storageLargestFile = String(s.largestFile);
			storageLargestWorkspace = String(s.largestWorkspace);
			notifySaved();
		});
	}

	async function toggleSuspend(user: AdminUser) {
		await task.run(`user:${user.id}`, async () => {
			if (user.suspended) {
				await api.admin.unsuspendUser({ userId: user.id });
			} else {
				await api.admin.suspendUser({ userId: user.id });
			}
			users = users.map((u) => (u.id === user.id ? { ...u, suspended: !user.suspended } : u));
			notifySaved();
		});
	}

	async function forceSignOut(user: AdminUser) {
		await task.run(`signout:${user.id}`, async () => {
			await api.admin.signOutUser({ userId: user.id });
			notifySaved();
		});
	}

	async function assignStaffMember() {
		if (!assignUserId.trim()) return;
		await task.run('staff:assign', async () => {
			await api.admin.assignStaff({ userId: assignUserId.trim(), role: assignRole });
			assignUserId = '';
			staff = (await api.admin.listStaff({})).staff;
			notifySaved();
		});
	}

	async function removeStaffMember(member: StaffMember) {
		await task.run(`staff:remove:${member.userId}`, async () => {
			await api.admin.removeStaff({ userId: member.userId });
			staff = staff.filter((s) => s.userId !== member.userId);
			notifySaved();
		});
	}

	function toggleWorkspacePermission(roleName: string, perm: WorkspacePermission) {
		workspaceRoles = workspaceRoles.map((entry) => {
			if (entry.role !== roleName) return entry;
			const has = entry.permissions.includes(perm);
			return {
				...entry,
				permissions: has ? entry.permissions.filter((p) => p !== perm) : [...entry.permissions, perm],
			};
		});
	}

	async function saveWorkspaceRole(entry: WorkspaceRole) {
		await task.run(`wsrole:${entry.role}`, async () => {
			const updated = await api.admin.updateWorkspaceRole({ role: entry.role, permissions: entry.permissions });
			workspaceRoles = workspaceRoles.map((r) => (r.role === updated.role ? updated : r));
			notifySaved();
		});
	}

	const formatTime = (ms: bigint) => new Date(Number(ms)).toLocaleString();
</script>

<svelte:head><title>{words.title} – {APP_NAME}</title></svelte:head>

<Screen title={words.title}>
	<Page>
		<div class="nav">
			{#each sections as item (item.value)}
				<Button
					text={item.text}
					variant={section === item.value ? 'primary' : 'secondary'}
					onclick={() => selectSection(item.value)}
				/>
			{/each}
		</div>

		{#if task.refused}
			<Notice text={i18n.reason(task.refused.key)} />
		{/if}

		{#if section === 'providers'}
			<Card title={words.providers.title}>
				{#each providers as provider (provider.id)}
					<Row
						title={provider.displayName}
						detail={`${provider.id} · ${provider.configured ? words.configured : words.notConfigured}`}
					>
						{#snippet end()}
							<div class="row-controls">
								{#if provider.kind === 'oauth'}
									<Button
										text={editingProvider === provider.id ? words.providers.done : words.providers.configure}
										variant="quiet"
										onclick={() =>
											editingProvider === provider.id ? (editingProvider = null) : openProviderConfig(provider)}
									/>
								{/if}
								<Choice
									label={provider.displayName}
									value={provider.enabled ? 'on' : 'off'}
									options={[
										{ value: 'on', text: words.enabled },
										{ value: 'off', text: words.disabled },
									]}
									onchange={(val) => void toggleProvider(provider, val === 'on')}
								/>
							</div>
						{/snippet}
					</Row>
					{#if editingProvider === provider.id}
						<div class="panel">
							<Field label={words.providers.clientId} bind:value={providerClientId} />
							<Field
								label={words.providers.clientSecret}
								kind="new-password"
								hint={words.providers.secretPlaceholder}
								bind:value={providerClientSecret}
							/>
							<Field label={words.providers.websiteUrl} bind:value={providerWebsiteUrl} />
							<Actions>
								<Button text={i18n.words.ui.cancel} variant="secondary" onclick={() => (editingProvider = null)} />
								<Button
									text={words.save}
									busy={task.busy === `provider-cfg:${provider.id}`}
									onclick={() => void saveProviderConfig(provider)}
								/>
							</Actions>
						</div>
					{/if}
				{/each}
			</Card>
		{:else if section === 'maintenance'}
			<Card title={words.maintenance.title}>
				<div class="panel">
					<div class="stack">
						<span class="label">{words.maintenance.status}</span>
						<Choice
							label={words.maintenance.status}
							value={maintenance.enabled ? 'on' : 'off'}
							options={[
								{ value: 'off', text: words.disabled },
								{ value: 'on', text: words.enabled },
							]}
							onchange={(val) => (maintenance = { ...maintenance, enabled: val === 'on' })}
						/>
					</div>
					<Field
						label={words.maintenance.message}
						hint={words.maintenance.messageHint}
						bind:value={maintenance.message}
					/>
					<div class="stack">
						<span class="label">{words.maintenance.allowAdmins}</span>
						<Choice
							label={words.maintenance.allowAdmins}
							value={maintenance.allowAdmins ? 'on' : 'off'}
							options={[
								{ value: 'on', text: words.enabled },
								{ value: 'off', text: words.disabled },
							]}
							onchange={(val) => (maintenance = { ...maintenance, allowAdmins: val === 'on' })}
						/>
					</div>
					<Actions>
						<Button text={words.save} busy={task.busy === 'maintenance'} onclick={() => void saveMaintenance()} />
					</Actions>
				</div>
			</Card>
		{:else if section === 'storage'}
			<Card title={words.storage.title}>
				<div class="panel">
					<div class="stack">
						<span class="label">{words.storage.status}</span>
						<Choice
							label={words.storage.status}
							value={storage.enabled ? 'on' : 'off'}
							options={[
								{ value: 'off', text: words.disabled },
								{ value: 'on', text: words.enabled },
							]}
							onchange={(val) => (storage = { ...storage, enabled: val === 'on' })}
						/>
					</div>
					<Field label={words.storage.endpoint} bind:value={storage.endpoint} />
					<Field label={words.storage.region} bind:value={storage.region} />
					<Field label={words.storage.bucket} bind:value={storage.bucket} />
					<Field label={words.storage.accessKey} bind:value={storage.accessKey} />
					<Field
						label={words.storage.secretKey}
						kind="new-password"
						hint={storage.hasSecretKey ? words.storage.secretKeyHint : undefined}
						bind:value={storageSecretKey}
					/>
					<Field label={words.storage.largestFile} bind:value={storageLargestFile} />
					<Field label={words.storage.largestWorkspace} bind:value={storageLargestWorkspace} />
					<Actions>
						<Button text={words.save} busy={task.busy === 'storage'} onclick={() => void saveStorage()} />
					</Actions>
				</div>
			</Card>
		{:else if section === 'users'}
			<div class="search-row">
				<Search label={words.users.search} bind:value={userQuery} oninput={() => void loadSection('users')} />
			</div>
			<Card title={words.users.title}>
				{#if users.length === 0}
					<Empty icon="users" title={words.users.empty} />
				{:else}
					{#each users as user (user.id)}
						<Row
							title={user.name || user.email}
							detail={`${user.email} · ${words.users.workspaces(Number(user.workspaceCount))}`}
						>
							{#snippet end()}
								<div class="row-controls">
									<Badge
										text={user.suspended ? words.users.suspended : words.users.active}
										tone={user.suspended ? 'danger' : 'accent'}
									/>
									{#if perms.has('users_manage')}
										<Button
											text={user.suspended ? words.users.unsuspend : words.users.suspend}
											variant={user.suspended ? 'secondary' : 'danger'}
											busy={task.busy === `user:${user.id}`}
											onclick={() => void toggleSuspend(user)}
										/>
										<Button
											text={words.users.signOut}
											variant="quiet"
											busy={task.busy === `signout:${user.id}`}
											onclick={() => void forceSignOut(user)}
										/>
									{/if}
								</div>
							{/snippet}
						</Row>
					{/each}
				{/if}
			</Card>
		{:else if section === 'staff'}
			<Card title={words.staff.title}>
				{#if staff.length === 0}
					<Empty icon="shield" title={words.staff.empty} />
				{:else}
					{#each staff as member (member.userId)}
						<Row title={member.name || member.email} detail={member.email}>
							{#snippet end()}
								<div class="row-controls">
									<Badge text={member.role} tone="accent" />
									{#if perms.has('staff_manage')}
										<Button
											text={words.staff.remove}
											variant="danger"
											busy={task.busy === `staff:remove:${member.userId}`}
											onclick={() => void removeStaffMember(member)}
										/>
									{/if}
								</div>
							{/snippet}
						</Row>
					{/each}
				{/if}
			</Card>

			{#if perms.has('staff_manage')}
				<Card title={words.staff.assignTitle}>
					<div class="panel">
						<Field label={words.staff.userId} bind:value={assignUserId} />
						<div class="stack">
							<span class="label">{words.staff.role}</span>
							<Choice
								label={words.staff.role}
								value={assignRole}
								options={ADMIN_ROLES.map((r) => ({ value: r, text: r }))}
								onchange={(val) => (assignRole = val)}
							/>
						</div>
						<Actions>
							<Button
								text={words.staff.assign}
								busy={task.busy === 'staff:assign'}
								enabled={assignUserId.trim().length > 0}
								onclick={() => void assignStaffMember()}
							/>
						</Actions>
					</div>
				</Card>
			{/if}

			{#if adminRoles.length > 0}
				<Card title={words.staff.rolesTitle}>
					{#each adminRoles as roleInfo (roleInfo.role)}
						<Row title={roleInfo.role} detail={roleInfo.permissions.join(', ')} />
					{/each}
				</Card>
			{/if}
		{:else if section === 'workspaceRoles'}
			<Card title={words.workspaceRoles.title}>
				{#each workspaceRoles as entry (entry.role)}
					<div class="panel">
						<div class="role-header">
							<span class="role-title">{entry.role}</span>
							<Badge text={String(entry.permissions.length)} tone="neutral" />
						</div>
						<div class="perm-grid">
							{#each WORKSPACE_PERMISSIONS as perm (perm)}
								<Button
									text={perm}
									variant={entry.permissions.includes(perm) ? 'primary' : 'secondary'}
									onclick={() => toggleWorkspacePermission(entry.role, perm)}
								/>
							{/each}
						</div>
						<Actions>
							<Button
								text={words.workspaceRoles.save}
								busy={task.busy === `wsrole:${entry.role}`}
								onclick={() => void saveWorkspaceRole(entry)}
							/>
						</Actions>
					</div>
				{/each}
			</Card>
		{:else if section === 'audit'}
			<Card title={words.audit.title}>
				{#if auditLogs.length === 0}
					<Empty icon="notes" title={words.audit.empty} />
				{:else}
					{#each auditLogs as entry (entry.id)}
						<Row
							title={`${entry.action}${entry.target ? ` · ${entry.target}` : ''}`}
							detail={`${entry.actorEmail} · ${formatTime(entry.createdAtMs)}`}
						/>
					{/each}
				{/if}
			</Card>
		{/if}
	</Page>
</Screen>

{#if toast}
	<Toast text={toast} ongone={() => (toast = null)} />
{/if}

<style>
	.nav {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}

	.search-row {
		display: grid;
	}

	.panel {
		display: grid;
		gap: 16px;
		padding: 16px;
	}

	.stack {
		display: grid;
		gap: 8px;
	}

	.label {
		color: var(--ui-text-2);
		font-size: var(--ui-text-sm);
		font-weight: var(--ui-weight-medium);
	}

	.row-controls {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: 8px;
	}

	.role-header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 8px;
	}

	.role-title {
		color: var(--ui-text);
		font-weight: var(--ui-weight-medium);
		text-transform: capitalize;
	}

	.perm-grid {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
</style>
