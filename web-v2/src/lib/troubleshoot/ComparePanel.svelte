<script lang="ts">
	import type { LoggedRelease } from '#lib/api/logs.js';
	import Panel from './Panel.svelte';
	import { compareRows } from './scoring.js';

	let { a, b, rankA, rankB }: { a: LoggedRelease; b: LoggedRelease; rankA: number; rankB: number } =
		$props();
	const rows = $derived(compareRows(a, b));
</script>

<Panel title="Comparing #{rankA} and #{rankB}" id="compare-title">
	<div class="scroll">
		<table>
			<thead>
				<tr><th><span class="sr-only">What</span></th><th>#{rankA}</th><th>#{rankB}</th></tr>
			</thead>
			<tbody>
				{#each rows as r (r.label)}
					<tr>
						<th scope="row">{r.label}</th>
						<td class={{ better: r.better === 'a' }}>{r.a}</td>
						<td class={{ better: r.better === 'b' }}>{r.b}</td>
					</tr>
				{/each}
			</tbody>
		</table>
	</div>
</Panel>

<style>
	.scroll {
		overflow-x: auto;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--fs-sm);
	}
	th,
	td {
		text-align: left;
		padding: 10px 8px 10px 0;
		border-bottom: 1px solid var(--line-soft);
		overflow-wrap: anywhere;
	}
	thead th {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	th[scope='row'] {
		color: var(--text-lo);
		font-weight: 500;
	}
	.better {
		color: var(--ok);
		font-weight: 650;
	}
</style>
