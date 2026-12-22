<script lang="ts">
	import KeyRound from '@lucide/svelte/icons/key-round';
	import Plus from '@lucide/svelte/icons/plus';
	import { Confirm, EditorSheet, Modal, SectionCard, copyText, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import { createApiKey, revokeApiKey, type ApiKey } from '#lib/api/keys.js';
	import ItemRow from '../ItemRow.svelte';
	import { keySub, sortKeys } from './connections.js';

	let { keys }: { keys: ApiKey[] } = $props();

	const sorted = $derived(sortKeys(keys));
	let creating = $state(false);
	let name = $state('');
	let made = $state<{ name: string; key: string } | null>(null);
	let revoking = $state<ApiKey | null>(null);

	async function create() {
		const n = name.trim();
		if (!n) throw new Error('Name the key after the app that will use it.');
		const { key } = await createApiKey(n);
		creating = false;
		name = '';
		made = { name: n, key };
		await invalidateAll();
	}

	async function revoke(k: ApiKey) {
		await revokeApiKey(k.id);
		revoking = null;
		await invalidateAll();
		toasts.show(`Revoked ${k.name}`);
	}
</script>

<SectionCard
	id="api-keys"
	title="API keys"
	help="A key is shown once, when you make it. After that only its last four characters."
>
	{#snippet actions()}
		<button class="btn btn-ghost btn-sm" onclick={() => (creating = true)}>
			<Plus size={16} /> New key
		</button>
	{/snippet}
	{#if sorted.length === 0}<p class="none">
			No keys yet. Kobbler needs one to ask for things.
		</p>{/if}
	{#each sorted as k (k.id)}
		<ItemRow title={k.name} sub={keySub(k)} dim={k.revoked}>
			{#snippet lead()}<span class="ic" aria-hidden="true"><KeyRound size={18} /></span>{/snippet}
			{#if !k.revoked}<button class="btn btn-quiet btn-sm danger" onclick={() => (revoking = k)}>
					Revoke
				</button>{/if}
		</ItemRow>
	{/each}
</SectionCard>

{#if creating}
	<EditorSheet
		title="New API key"
		submitLabel="Make key"
		busyLabel="Making…"
		onSubmit={create}
		onClose={() => (creating = false)}
		width="480px"
		hint="Name it after the app that will use it, so you know which to revoke later."
	>
		<label class="wide">
			Name<input class="input" bind:value={name} required placeholder="Kobbler" />
		</label>
	</EditorSheet>
{/if}
{#if made}
	{const m = $derived(made)}
	<Modal title="Your new key for {m.name}" onClose={() => (made = null)} width="520px">
		<p class="once">
			Copy it now. kobload only shows it this once; after this you'll see its last four characters.
		</p>
		<code class="key">{m.key}</code>
		{#snippet footer()}
			<button class="btn btn-quiet" onclick={() => (made = null)}>Done</button>
			<button class="btn btn-primary" onclick={() => copyText(m.key, 'Key copied')}>
				Copy key
			</button>
		{/snippet}
	</Modal>
{/if}
{#if revoking}
	{const k = $derived(revoking)}
	<Confirm
		title="Revoke {k.name}?"
		message="Anything using this key stops reaching kobload straight away. This can't be undone; make a new key instead."
		confirmLabel="Revoke"
		onCancel={() => (revoking = null)}
		onConfirm={() => revoke(k)}
	/>
{/if}

<style>
	.ic {
		display: grid;
		place-items: center;
		color: var(--text-lo);
		flex: none;
	}
	.none,
	.once {
		color: var(--text-lo);
		font-size: var(--fs-sm);
		padding: 8px 0;
	}
	.key {
		display: block;
		padding: 12px;
		border-radius: var(--r2);
		background: var(--elev2);
		font-size: var(--fs-md);
		overflow-wrap: anywhere;
		user-select: all;
	}
	.danger {
		color: var(--err);
	}
</style>
