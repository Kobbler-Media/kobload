<script lang="ts">
	import { clearQuery, openFromQuery } from '#lib/settings/find.svelte.js';
	import Plus from '@lucide/svelte/icons/plus';
	import { Confirm, SectionCard, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import { deleteWebhook, updateWebhook, type Webhook } from '#lib/api/webhooks.js';
	import ItemRow from '../ItemRow.svelte';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import { shortUrl, webhookSub } from './connections.js';
	import WebhookEditor from './WebhookEditor.svelte';

	let { hooks }: { hooks: Webhook[] } = $props();
	let editing = $state<Webhook | null | undefined>(undefined);

	openFromQuery(
		() => hooks,
		(x) => (editing = x)
	);
	function close() {
		editing = undefined;
		void clearQuery();
	}
	let deleting = $state<Webhook | null>(null);

	async function toggle(w: Webhook) {
		try {
			await updateWebhook(w.id, { enabled: !w.enabled });
			await invalidateAll();
			toasts.show(w.enabled ? 'Webhook turned off' : 'Webhook turned on');
		} catch (e) {
			toasts.error("Couldn't change the webhook", e);
		}
	}

	async function remove(w: Webhook) {
		await deleteWebhook(w.id);
		deleting = null;
		await invalidateAll();
		toasts.show('Webhook deleted');
	}
</script>

<SectionCard
	id="webhooks"
	title="Webhooks"
	help="Tell another app when a download starts, finishes or fails."
>
	{#snippet actions()}
		<button class="btn btn-ghost btn-sm" onclick={() => (editing = null)}>
			<Plus size={16} /> Add
		</button>
	{/snippet}
	{#if hooks.length === 0}<p class="none">None set up.</p>{/if}
	{#each hooks as w (w.id)}
		<ItemRow
			title={shortUrl(w.url)}
			sub={webhookSub(w)}
			dim={!w.enabled}
			pill={w.enabled ? { label: 'On', tone: 'ok' } : { label: 'Off', tone: 'quiet' }}
			onopen={() => (editing = w)}
		>
			<MoreMenu label="More for {shortUrl(w.url)}">
				<button role="menuitem" onclick={() => (editing = w)}>Edit</button>
				<button role="menuitem" onclick={() => toggle(w)}>
					{w.enabled ? 'Turn off' : 'Turn on'}
				</button>
				<hr />
				<button role="menuitem" class="danger" onclick={() => (deleting = w)}>Delete…</button>
			</MoreMenu>
		</ItemRow>
	{/each}
</SectionCard>

{#if editing !== undefined}
	<WebhookEditor hook={editing} onClose={close} onSaved={invalidateAll} />
{/if}
{#if deleting}
	{const w = $derived(deleting)}
	<Confirm
		title="Delete this webhook?"
		message="{shortUrl(w.url)} stops hearing about downloads."
		onCancel={() => (deleting = null)}
		onConfirm={() => remove(w)}
	/>
{/if}

<style>
	.none {
		color: var(--text-lo);
		font-size: var(--fs-sm);
		padding: 8px 0;
	}
</style>
