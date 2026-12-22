<script lang="ts">
	import { clearQuery, openFromQuery } from '#lib/settings/find.svelte.js';
	import Folder from '@lucide/svelte/icons/folder';
	import Plus from '@lucide/svelte/icons/plus';
	import { Confirm, EmptyState, IconTile, SectionCard, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import {
		deleteWatchFolder,
		retryWatchFolder,
		scanWatchFolder,
		type WatchFolder
	} from '#lib/api/watch-folders.js';
	import ItemRow from '../ItemRow.svelte';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import FolderEditor from './FolderEditor.svelte';
	import { folderPill, folderProblem, folderSub } from './folders.js';

	let { folders }: { folders: WatchFolder[] } = $props();
	let editing = $state<WatchFolder | null | undefined>(undefined);

	openFromQuery(
		() => folders,
		(x) => (editing = x)
	);
	function close() {
		editing = undefined;
		void clearQuery();
	}
	let deleting = $state<WatchFolder | null>(null);
	let busy = $state<string | null>(null);

	async function run(f: WatchFolder, what: 'scan' | 'retry') {
		busy = f.id;
		try {
			await (what === 'scan' ? scanWatchFolder(f.id) : retryWatchFolder(f.id));
			toasts.show(what === 'scan' ? `Checking ${f.name}` : `Trying ${f.name} again`);
			await invalidateAll();
		} catch (e) {
			toasts.error(`Couldn't check ${f.name}`, e);
		} finally {
			busy = null;
		}
	}

	async function remove(f: WatchFolder) {
		await deleteWatchFolder(f.id);
		deleting = null;
		await invalidateAll();
		toasts.show(`Stopped watching ${f.name}`);
	}
</script>

<SectionCard
	id="watch-folders"
	title="Watch folders"
	help="Folders kobload checks for files you drop in yourself, then sends to Kobbler."
>
	{#snippet actions()}
		<button class="btn btn-primary btn-sm" onclick={() => (editing = null)}>
			<Plus size={16} /> Add folder
		</button>
	{/snippet}
	{#if folders.length === 0}
		<EmptyState
			title="No folders watched"
			detail="Add one and anything you drop in it is sent on, like a download."
		/>
	{/if}
	{#each folders as f (f.id)}
		{const problem = $derived(folderProblem(f))}
		<ItemRow
			title={f.name}
			sub={folderSub(f)}
			pill={folderPill(f)}
			dim={!f.enabled}
			onopen={() => (editing = f)}
		>
			{#snippet lead()}<IconTile size="sm" tone="quiet"><Folder /></IconTile>{/snippet}
			{#if problem}
				<button
					class="btn btn-quiet btn-sm"
					disabled={busy === f.id}
					onclick={() => run(f, 'retry')}
				>
					Retry
				</button>
			{:else}
				<button
					class="btn btn-quiet btn-sm"
					disabled={busy === f.id || !f.enabled}
					onclick={() => run(f, 'scan')}
				>
					Check now
				</button>
			{/if}
			<MoreMenu label="More for {f.name}">
				<button role="menuitem" onclick={() => (editing = f)}>Edit</button>
				<button role="menuitem" disabled={!f.enabled} onclick={() => run(f, 'scan')}>
					Check now
				</button>
				<hr />
				<button role="menuitem" class="danger" onclick={() => (deleting = f)}>
					Stop watching…
				</button>
			</MoreMenu>
		</ItemRow>
		{#if problem}<p class="problem" role="status">{problem}</p>{/if}
	{/each}
</SectionCard>

{#if editing !== undefined}
	<FolderEditor folder={editing} onClose={close} onSaved={invalidateAll} />
{/if}
{#if deleting}
	{const f = $derived(deleting)}
	<Confirm
		title="Stop watching {f.name}?"
		message="kobload forgets this folder. The files in it stay where they are."
		confirmLabel="Stop watching"
		onCancel={() => (deleting = null)}
		onConfirm={() => remove(f)}
	/>
{/if}

<style>
	.problem {
		margin: -4px 0 8px;
		color: var(--err);
		font-size: var(--fs-sm);
	}
</style>
