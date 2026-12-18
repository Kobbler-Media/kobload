<script lang="ts">
	import { toasts } from '@koblibs/ui';
	import { goto } from '$app/navigation';
	import { scoreAgainstWant } from '#lib/api/logs.js';
	import { route } from '#lib/shell/link.js';
	import Panel from './Panel.svelte';

	let { want, title = 'Try another name against this search' }: { want: string; title?: string } =
		$props();
	let name = $state('');
	let busy = $state(false);

	async function score(e: SubmitEvent) {
		e.preventDefault();
		if (!name.trim()) return;
		busy = true;
		try {
			const { session_id } = await scoreAgainstWant(want, name.trim());
			name = '';
			await goto(route('/troubleshoot/searches/[id]', { id: session_id }));
		} catch (err) {
			toasts.error("Couldn't score that name", err);
		} finally {
			busy = false;
		}
	}
</script>

<Panel {title} id="try-title">
	<form onsubmit={score}>
		<label class="sr-only" for="try-name">Release name</label>
		<input
			id="try-name"
			class="input"
			placeholder="Paste a release name"
			bind:value={name}
			autocomplete="off"
			spellcheck="false"
		/>
		<button class="btn btn-ghost btn-sm" disabled={busy || !name.trim()}>
			{busy ? 'Scoring…' : 'Score it'}
		</button>
	</form>
	<p class="muted">A dry run: nothing is downloaded.</p>
</Panel>

<style>
	form {
		display: grid;
		gap: 10px;
		justify-items: start;
	}
	.input {
		width: 100%;
	}
	p {
		margin-top: 8px;
		font-size: var(--fs-xs);
	}
</style>
