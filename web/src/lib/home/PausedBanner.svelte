<script lang="ts">
	import Clock from '@lucide/svelte/icons/clock';
	import { Menu, toasts } from '@koblibs/ui';
	import type { PauseState } from '#lib/api/types.js';
	import { PAUSE_CHOICES, pausedTitle, type PauseChoice } from '#lib/downloads/pause.js';
	import { pausing } from '#lib/downloads/pausing.svelte.js';

	let { pause, waiting }: { pause: Pick<PauseState, 'until'>; waiting: number } = $props();

	let open = $state(false);
	let busy = $state(false);

	async function run(fn: () => Promise<void>, done: string, fail: string) {
		open = false;
		busy = true;
		try {
			await fn();
			toasts.show(done);
		} catch (e) {
			toasts.error(fail, e);
		} finally {
			busy = false;
		}
	}
	const change = (c: PauseChoice) =>
		run(() => pausing.pause(c), 'Pause changed', "Couldn't change the pause");
</script>

<section class="banner" aria-label="Downloads paused">
	<span class="icon"><Clock size={18} aria-hidden="true" /></span>
	<div class="text">
		<strong>{pausedTitle(pause, new Date())}</strong>
		<span>
			{waiting
				? `${waiting} download${waiting === 1 ? ' is' : 's are'} waiting where ${waiting === 1 ? 'it' : 'they'} stopped. `
				: ''}New finds queue up. Kobbler can still stream.
		</span>
	</div>
	<span class="anchor">
		<button
			type="button"
			class="btn btn-ghost"
			disabled={busy}
			aria-haspopup="menu"
			aria-expanded={open}
			onclick={() => (open = !open)}
		>
			Change
		</button>
		<Menu {open} onClose={() => (open = false)} label="Pause for" width="260px">
			{#each PAUSE_CHOICES as c (c.id)}
				<button type="button" role="menuitem" onclick={() => change(c.id)}>{c.label}</button>
			{/each}
		</Menu>
	</span>
	<button
		type="button"
		class="btn btn-primary"
		disabled={busy}
		onclick={() => run(() => pausing.resume(), 'Downloads resumed', "Couldn't resume downloads")}
	>
		Resume now
	</button>
</section>

<style>
	.banner {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 16px;
		padding: 18px 20px;
		border-radius: var(--r4);
		border: 1px solid color-mix(in srgb, var(--warn) 50%, var(--line));
		background: color-mix(in srgb, var(--warn) 10%, var(--elev1));
	}
	.icon {
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border-radius: 50%;
		background: color-mix(in srgb, var(--warn) 18%, transparent);
		color: var(--warn);
	}
	.text {
		flex: 1 1 280px;
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.text span {
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.anchor {
		position: relative;
	}
</style>
