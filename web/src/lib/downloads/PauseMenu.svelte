<script lang="ts">
	import CirclePause from '@lucide/svelte/icons/circle-pause';
	import Play from '@lucide/svelte/icons/play';
	import { Menu, toasts } from '@koblibs/ui';
	import { onMount } from 'svelte';
	import { PAUSE_CHOICES, type PauseChoice } from './pause.js';
	import { pausing } from './pausing.svelte.js';

	let { small = false, label = 'Pause downloads' }: { small?: boolean; label?: string } = $props();

	let open = $state(false);
	let busy = $state(false);
	const paused = $derived(!!pausing.state?.paused);

	onMount(() => {
		if (!pausing.state) void pausing.refresh();
	});

	async function pick(choice: PauseChoice) {
		open = false;
		busy = true;
		try {
			await pausing.pause(choice);
			toasts.show('Downloads paused. Kobbler can still stream.');
		} catch (e) {
			toasts.error("Couldn't pause downloads", e);
		} finally {
			busy = false;
		}
	}

	async function resume() {
		busy = true;
		try {
			await pausing.resume();
			toasts.show('Downloads resumed');
		} catch (e) {
			toasts.error("Couldn't resume downloads", e);
		} finally {
			busy = false;
		}
	}
</script>

{#if paused}
	<button
		type="button"
		class={['btn btn-quiet', { 'btn-sm': small }]}
		disabled={busy}
		onclick={resume}
	>
		<Play size={16} aria-hidden="true" /> Resume downloads
	</button>
{:else}
	<span class="anchor">
		<button
			type="button"
			class={['btn btn-quiet', { 'btn-sm': small }]}
			disabled={busy}
			aria-haspopup="menu"
			aria-expanded={open}
			onclick={() => (open = !open)}
		>
			<CirclePause size={16} aria-hidden="true" />
			{label}
		</button>
		<Menu {open} onClose={() => (open = false)} label="Pause downloads" width="260px">
			<p class="hint">Streams in Kobbler keep working.</p>
			{#each PAUSE_CHOICES as c (c.id)}
				<button type="button" role="menuitem" onclick={() => pick(c.id)}>{c.label}</button>
			{/each}
		</Menu>
	</span>
{/if}

<style>
	.anchor {
		position: relative;
		display: inline-flex;
	}
	.hint {
		margin: 4px 12px 6px;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
</style>
