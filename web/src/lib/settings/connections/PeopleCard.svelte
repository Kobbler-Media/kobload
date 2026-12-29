<script lang="ts">
	import { clearQuery, openFromQuery } from '#lib/settings/find.svelte.js';
	import Plus from '@lucide/svelte/icons/plus';
	import { Avatar, Confirm, SectionCard, formatDate, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import { logoutEverywhere } from '#lib/api/account.js';
	import { deleteUser, type User } from '#lib/api/users.js';
	import { signOut } from '#lib/shell/signOut.js';
	import { auth } from '#lib/state/auth.svelte.js';
	import ItemRow from '../ItemRow.svelte';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import PersonEditor from './PersonEditor.svelte';

	let { users }: { users: User[] } = $props();

	const meId = $derived(auth.me?.id);
	const sorted = $derived(
		[...users].sort(
			(a, b) => Number(b.id === meId) - Number(a.id === meId) || a.email.localeCompare(b.email)
		)
	);
	let editing = $state<User | null | undefined>(undefined);

	openFromQuery(
		() => users,
		(x) => (editing = x)
	);
	function close() {
		editing = undefined;
		void clearQuery();
	}
	let deleting = $state<User | null>(null);
	let everywhere = $state(false);

	const since = (u: User) => `Added ${formatDate(u.created_at).split(',')[0]}`;

	async function remove(u: User) {
		await deleteUser(u.id);
		deleting = null;
		await invalidateAll();
		toasts.show(`${u.email} can no longer sign in`);
	}

	async function signOutEverywhere() {
		await logoutEverywhere();
		everywhere = false;
		await signOut();
	}
</script>

<SectionCard id="people" title="People" help="Who can sign in to kobload.">
	{#snippet actions()}
		<button class="btn btn-ghost btn-sm" onclick={() => (editing = null)}>
			<Plus size={16} /> Invite
		</button>
	{/snippet}
	{#each sorted as u (u.id)}
		{const me = $derived(u.id === meId)}
		<ItemRow title={u.email} sub={me ? `You · ${since(u)}` : since(u)} onopen={() => (editing = u)}>
			{#snippet lead()}<Avatar name={u.email} size={36} />{/snippet}
			{#if me}<button class="btn btn-quiet btn-sm" onclick={() => (everywhere = true)}>
					Sign out everywhere
				</button>{/if}
			<MoreMenu label="More for {u.email}">
				<button role="menuitem" onclick={() => (editing = u)}>Change email or password</button>
				{#if !me && users.length > 1}
					<hr />
					<button role="menuitem" class="danger" onclick={() => (deleting = u)}>Delete…</button>
				{/if}
			</MoreMenu>
		</ItemRow>
	{/each}
</SectionCard>

{#if editing !== undefined}
	<PersonEditor user={editing} onClose={close} onSaved={invalidateAll} />
{/if}
{#if deleting}
	{const u = $derived(deleting)}
	<Confirm
		title="Delete {u.email}?"
		message="They're signed out everywhere and can't sign in again."
		onCancel={() => (deleting = null)}
		onConfirm={() => remove(u)}
	/>
{/if}
{#if everywhere}
	<Confirm
		title="Sign out everywhere?"
		message="Signs you out on every browser and device, this one included. API keys keep working."
		confirmLabel="Sign out everywhere"
		onCancel={() => (everywhere = false)}
		onConfirm={signOutEverywhere}
	/>
{/if}
