<script lang="ts">
	import { Segmented, toasts } from '@koblibs/ui';
	import { interpret } from '#lib/api/tools.js';
	import { MEDIA_KINDS, readName } from './reading.js';
	import Panel from './Panel.svelte';

	let name = $state('');
	let kind = $state('movies');
	let busy = $state(false);
	let fields = $state<[string, string][] | null>(null);

	async function read(e: SubmitEvent) {
		e.preventDefault();
		if (!name.trim()) return;
		busy = true;
		try {
			fields = readName(await interpret(name.trim(), kind));
		} catch (err) {
			toasts.error("Couldn't read that name", err);
		} finally {
			busy = false;
		}
	}
</script>

<Panel title="Score a release name" id="read-title">
	<p class="muted help">
		Paste any release name to see how kobload reads it. To score it against something you want, use
		"Score a release name" on that want.
	</p>
	<form onsubmit={read}>
		<label class="sr-only" for="read-name">Release name</label>
		<input
			id="read-name"
			class="input"
			placeholder="Bad.Monkey.S02E02.1080p.ATVP.WEB-DL"
			bind:value={name}
			autocomplete="off"
			spellcheck="false"
		/>
		<Segmented label="What it is" options={MEDIA_KINDS} bind:value={kind} />
		<button class="btn btn-ghost btn-sm" disabled={busy || !name.trim()}>
			{busy ? 'Reading…' : 'Read it'}
		</button>
	</form>
	{#if fields}
		<dl>
			{#each fields as [k, v] (k)}
				<dt>{k}</dt>
				<dd>{v}</dd>
			{/each}
		</dl>
	{/if}
</Panel>

<style>
	.help {
		font-size: var(--fs-sm);
		margin-bottom: 12px;
	}
	form {
		display: grid;
		gap: 10px;
		justify-items: start;
	}
	form .input {
		width: 100%;
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 6px 16px;
		margin-top: 16px;
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		overflow-wrap: anywhere;
	}
</style>
