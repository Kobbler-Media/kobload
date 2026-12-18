<script lang="ts">
	import { untrack } from 'svelte';
	import { ChipSelect, Confirm, EditorSheet, SecretInput, Switch, toasts } from '@koblibs/ui';
	import {
		WEBHOOK_EVENTS,
		createWebhook,
		deleteWebhook,
		updateWebhook,
		type Webhook
	} from '#lib/api/webhooks.js';
	import { EVENT_LABELS, shortUrl } from './connections.js';

	let {
		hook,
		onClose,
		onSaved
	}: { hook: Webhook | null; onClose: () => void; onSaved: () => Promise<void> } = $props();

	const h0 = untrack(() => hook);
	let url = $state(h0?.url ?? '');
	let secret = $state('');
	let events = $state<string[]>([...(h0?.events ?? [])]);
	let enabled = $state(h0?.enabled ?? true);
	let deleting = $state(false);
	const options = WEBHOOK_EVENTS.map((e) => ({ value: e, label: EVENT_LABELS[e] }));

	async function save() {
		const u = url.trim();
		if (!/^https?:\/\//.test(u))
			throw new Error('The address has to start with http:// or https://.');
		const s = secret.trim();
		if (h0) await updateWebhook(h0.id, { url: u, events, enabled, ...(s ? { secret: s } : {}) });
		else await createWebhook({ url: u, events, ...(s ? { secret: s } : {}) });
		toasts.show(h0 ? 'Webhook saved' : 'Webhook added');
		await onSaved();
		onClose();
	}

	async function remove() {
		if (!h0) return;
		await deleteWebhook(h0.id);
		deleting = false;
		toasts.show('Webhook deleted');
		await onSaved();
		onClose();
	}
</script>

<EditorSheet
	title={h0 ? shortUrl(h0.url) : 'New webhook'}
	subtitle="kobload posts to this address when a download changes."
	onSubmit={save}
	{onClose}
	bottomSheet
	width="560px"
>
	{#snippet footerStart()}
		{#if h0}<button type="button" class="btn btn-quiet danger" onclick={() => (deleting = true)}>
				Delete
			</button>{/if}
	{/snippet}
	<label class="wide">
		Address<input
			class="input"
			type="url"
			bind:value={url}
			required
			placeholder="https://example.com/hooks/kobload"
		/>
	</label>
	<label class="wide">
		Secret
		<SecretInput
			bind:value={secret}
			placeholder={h0 ? 'Leave empty to keep the current one' : 'Optional'}
		/>
		<span class="help">
			Signs each message (HMAC-SHA256) so the other app can tell it came from kobload.
		</span>
	</label>
	<div class="wide field">
		<span class="lbl">Tell it when a download is</span>
		<ChipSelect label="Events" {options} bind:value={events} />
		<span class="help">{events.length ? '' : 'None picked means every event.'}</span>
	</div>
	{#if h0}
		<div class="wide toggle">
			<span class="name">On</span>
			<Switch checked={enabled} label="Webhook on" onchange={(v) => (enabled = v)} />
		</div>
	{/if}
</EditorSheet>

{#if deleting && h0}
	<Confirm
		title="Delete this webhook?"
		message="{shortUrl(h0.url)} stops hearing about downloads."
		onCancel={() => (deleting = false)}
		onConfirm={remove}
	/>
{/if}

<style>
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
	}
	.lbl {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.help {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.toggle {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	.name {
		font-weight: 600;
		color: var(--text-hi);
	}
	.danger {
		color: var(--err);
	}
</style>
