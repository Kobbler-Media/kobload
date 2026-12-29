<script lang="ts">
	import { untrack } from 'svelte';
	import { refreshAll } from '$app/navigation';
	import { CheckList, SectionCard, SettingRow, toasts, type Check } from '@koblibs/ui';
	import { saveSolver, testSolver, type Solver } from '#lib/api/solver.js';
	import { testTicks } from './checks.js';

	let { solver }: { solver: Solver } = $props();

	let address = $state(untrack(() => solver.address ?? ''));
	let busy = $state(false);
	let result = $state<Check[] | null>(null);
	const changed = $derived(address.trim() !== (solver.address ?? ''));
	const id = $props.id();

	async function test() {
		busy = true;
		result = [{ state: 'pending', title: 'Opening a page. This can take a minute…' }];
		try {
			result = testTicks(await testSolver(), 'It works');
		} catch (e) {
			result = testTicks({ success: false, message: e instanceof Error ? e.message : '' });
		} finally {
			busy = false;
		}
	}

	async function save() {
		busy = true;
		result = null;
		try {
			const saved = await saveSolver({ address: address.trim() || null });
			address = saved.address ?? '';
			toasts.show(saved.address ? 'Saved the solver' : 'Removed the solver');
			await refreshAll();
			if (saved.address) await test();
		} catch (e) {
			toasts.error("Couldn't save the solver", e);
		} finally {
			busy = false;
		}
	}
</script>

<SectionCard
	id="solver"
	title="Browser checks"
	help="Some sites, 1337x among them, only answer a real browser. Byparr or FlareSolverr gets kobload past that."
>
	<SettingRow
		label="Solver address"
		help="Run it on the same network, so sites see the same address."
		forId="{id}-address"
	>
		<input
			id="{id}-address"
			class="input"
			type="url"
			placeholder="http://byparr:8191"
			autocomplete="off"
			bind:value={address}
		/>
		{#if changed}
			<button type="button" class="btn btn-quiet btn-sm" disabled={busy} onclick={save}>
				Save
			</button>
		{:else if solver.address}
			<button type="button" class="btn btn-ghost btn-sm" disabled={busy} onclick={test}>
				Test
			</button>
		{/if}
	</SettingRow>
	{#if result}<CheckList items={result} label="Solver test" />{/if}
</SectionCard>
