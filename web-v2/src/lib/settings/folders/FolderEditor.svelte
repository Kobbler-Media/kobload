<script lang="ts">
	import { untrack } from 'svelte';
	import {
		Confirm,
		EditorSheet,
		FolderBrowser,
		Segmented,
		SecretInput,
		Switch,
		folderName,
		toasts
	} from '@koblibs/ui';
	import {
		browseFolders,
		createWatchFolder,
		deleteWatchFolder,
		updateWatchFolder,
		type FolderKind,
		type WatchFolder
	} from '#lib/api/watch-folders.js';
	import { FOLDER_KINDS, toListing } from './folders.js';

	let {
		folder,
		onClose,
		onSaved
	}: { folder: WatchFolder | null; onClose: () => void; onSaved: () => Promise<void> } = $props();

	const f0 = untrack(() => folder);
	let path = $state(f0?.path ?? '');
	let name = $state(f0?.name ?? '');
	let kind = $state<FolderKind>(f0?.media_type ?? 'movie');
	let callback = $state(f0?.callback_url ?? '');
	let token = $state('');
	let recursive = $state(f0?.recursive ?? true);
	let enabled = $state(f0?.enabled ?? true);
	let browsing = $state(false);
	let deleting = $state(false);

	function picked(p: string) {
		if (!name.trim() || name === folderName(path)) name = folderName(p);
		path = p;
		browsing = false;
	}

	async function save() {
		const p = path.trim();
		const n = name.trim() || folderName(p);
		if (!p) throw new Error('Pick the folder to watch.');
		if (!callback.trim())
			throw new Error('Say where to send what turns up (the Kobbler ingest address).');
		const body = {
			path: p,
			name: n,
			media_type: kind,
			callback_url: callback.trim(),
			recursive,
			enabled,
			...(token.trim() ? { auth_token: token.trim() } : {})
		};
		if (f0) await updateWatchFolder(f0.id, body);
		else await createWatchFolder(body);
		toasts.show(f0 ? `Saved ${n}` : `Watching ${n}`);
		await onSaved();
		onClose();
	}

	async function remove() {
		if (!f0) return;
		await deleteWatchFolder(f0.id);
		deleting = false;
		toasts.show(`Stopped watching ${f0.name}`);
		await onSaved();
		onClose();
	}
</script>

<EditorSheet
	title={f0 ? f0.name : 'Watch a folder'}
	subtitle="kobload checks this folder for files you drop in yourself and sends them on."
	submitLabel={f0 ? 'Save' : 'Watch folder'}
	busyLabel="Saving…"
	onSubmit={save}
	{onClose}
	bottomSheet
>
	{#snippet footerStart()}
		{#if f0}<button type="button" class="btn btn-quiet danger" onclick={() => (deleting = true)}>
				Stop watching
			</button>{/if}
	{/snippet}
	<div class="wide field">
		<span class="lbl" id="folder-path">Folder</span>
		<div class="path">
			<input
				class="input"
				aria-labelledby="folder-path"
				bind:value={path}
				placeholder="/srv/drop"
				required
			/>
			<button type="button" class="btn btn-ghost" onclick={() => (browsing = true)}>Browse…</button>
		</div>
	</div>
	<label>
		Name<input class="input" bind:value={name} placeholder={folderName(path) || 'Drop folder'} />
	</label>
	<div class="field">
		<span class="lbl">What goes in it</span>
		<Segmented label="What goes in it" options={FOLDER_KINDS} bind:value={kind} />
	</div>
	<label class="wide">
		Send files to
		<input
			class="input"
			type="url"
			bind:value={callback}
			required
			placeholder="https://kobbler.example/api/v1/admin/ingest"
		/>
		<span class="help">Usually Kobbler's ingest address.</span>
	</label>
	<label class="wide">
		Sign-in token for that address
		<SecretInput
			bind:value={token}
			placeholder={f0?.auth_token ? 'Saved. Leave empty to keep it' : 'Optional'}
		/>
	</label>
	<div class="wide toggle">
		<div><span class="name">Look in subfolders</span></div>
		<Switch checked={recursive} label="Look in subfolders" onchange={(v) => (recursive = v)} />
	</div>
	<div class="wide toggle">
		<div>
			<span class="name">Watching</span><span class="help">
				Turn off to pause it without losing the settings.
			</span>
		</div>
		<Switch checked={enabled} label="Watching" onchange={(v) => (enabled = v)} />
	</div>
</EditorSheet>

{#if browsing}
	<FolderBrowser
		title="Pick the folder to watch"
		start={path}
		browse={async (p) => toListing(await browseFolders(p))}
		onSelect={picked}
		onClose={() => (browsing = false)}
	/>
{/if}
{#if deleting && f0}
	<Confirm
		title="Stop watching {f0.name}?"
		message="kobload forgets this folder. The files in it stay where they are."
		confirmLabel="Stop watching"
		onCancel={() => (deleting = false)}
		onConfirm={remove}
	/>
{/if}

<style>
	.field {
		display: flex;
		flex-direction: column;
		gap: 6px;
		min-width: 0;
	}
	.lbl {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.help {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.path {
		display: flex;
		gap: 8px;
	}
	.path .input {
		flex: 1;
		min-width: 0;
	}
	.toggle {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: 16px;
	}
	.toggle > div {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.name {
		font-weight: 600;
		color: var(--text-hi);
	}
	.danger {
		color: var(--err);
	}
</style>
