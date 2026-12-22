<script lang="ts">
	import { AdvancedBlock, formatBytes } from '@koblibs/ui';
	import type { LoggedRelease } from '#lib/api/logs.js';
	import { breakdownLines, rightChecks, type Thing } from './scoring.js';

	let {
		release: r,
		thing,
		learned
	}: { release: LoggedRelease; thing: Thing; learned: Set<string> } = $props();

	const lines = $derived(breakdownLines(r));
	const checks = $derived(rightChecks(r));
	const parsed = $derived(
		Object.entries(r.parsed_quality ?? {}).filter(
			([, v]) => v !== null && v !== undefined && v !== '' && v !== false
		)
	);
	const sign = (n: number) => (n > 0 ? `+${n}` : String(n));
	const isLearned = $derived(!!r.matched_pattern && learned.has(r.matched_pattern.toLowerCase()));
</script>

<div class="exp">
	<div class="cols">
		<section>
			<h3>How it scored {r.score}</h3>
			<table>
				<tbody>
					{#each lines as l, i (i)}
						<tr>
							<td>{l.label}</td><td class={['n', { neg: l.points < 0 }]}>{sign(l.points)}</td>
						</tr>
					{/each}
					<tr class="total"><td>Total</td><td class="n">{r.score} of 100</td></tr>
				</tbody>
			</table>
			{#if r.quality_score_breakdown?.rejected}
				<p class="bad">
					Ruled out by your rules{r.quality_score_breakdown.rejected_reason
						? `: ${r.quality_score_breakdown.rejected_reason}`
						: ''}.
				</p>
			{/if}
		</section>
		<section>
			<h3>Is it the right {thing === 'match' ? 'one' : thing}?</h3>
			{#if checks.length}
				<table>
					<tbody>
						{#each checks as c (c.label)}
							<tr>
								<td>{c.label}</td>
								<td class={['n', { bad: c.ok === false }]}>
									{c.value}{c.ok === true ? ' ✓' : c.ok === false ? ' ✗' : ''}
								</td>
							</tr>
						{/each}
					</tbody>
				</table>
			{:else}
				<p class="muted">This search didn't check that.</p>
			{/if}
			{#if r.match_explanation?.matched.length}
				<p class="words">
					Words we placed:
					{#each r.match_explanation.matched as m, i (i)}{i ? ', ' : ''}<span
							class={{ weak: m.weak }}
						>
							{m.value}
						</span>
						({m.slot.replace(/_/g, ' ')}{m.alias ? `, as "${m.alias}"` : ''}){/each}
				</p>
			{/if}
		</section>
	</div>
	<AdvancedBlock title="Raw details">
		<div class="cols">
			<section>
				<h3>How we read the name</h3>
				<dl>
					{#each parsed as [k, v] (k)}
						<dt>{k.replace(/^is_/, '').replace(/_/g, ' ')}</dt>
						<dd>{v === true ? 'yes' : String(v)}</dd>
					{/each}
				</dl>
			</section>
			<section>
				<h3>Matching and the release</h3>
				<dl>
					{#if r.match_mode}<dt>Match mode</dt>
						<dd>{r.match_mode}</dd>{/if}
					{#if r.matched_pattern}<dt>Matched name</dt>
						<dd>
							{r.matched_pattern}{#if isLearned}<span class="learned">remembered name</span>{/if}
						</dd>{/if}
					{#if r.match_score != null}<dt>Raw match score</dt>
						<dd>{r.match_score.toFixed(4)}</dd>{/if}
					{#if r.quality_score != null}<dt>Raw quality score</dt>
						<dd>{r.quality_score.toFixed(4)}</dd>{/if}
					{#if r.total_score != null}<dt>Raw total</dt>
						<dd>{r.total_score.toFixed(4)}</dd>{/if}
					<dt>Decision</dt>
					<dd>{r.decision}{r.decision_reason ? ` (${r.decision_reason})` : ''}</dd>
					{#if r.release_size}<dt>Size</dt>
						<dd>{formatBytes(r.release_size)}</dd>{/if}
					{#if r.protocol}<dt>Protocol</dt>
						<dd>{r.protocol}</dd>{/if}
					{#if r.release_guid}<dt>GUID</dt>
						<dd>{r.release_guid}</dd>{/if}
					{#if r.episode_key}<dt>Episode key</dt>
						<dd>{r.episode_key}</dd>{/if}
				</dl>
			</section>
		</div>
	</AdvancedBlock>
</div>

<style>
	.exp {
		margin: 4px 0 12px;
		padding: 16px;
		border: 1px solid var(--line-soft);
		border-radius: var(--r2);
		background: var(--elev2);
		display: grid;
		gap: 12px;
	}
	.cols {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 260px), 1fr));
		gap: 20px;
	}
	h3 {
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-lo);
		margin-bottom: 8px;
	}
	table {
		width: 100%;
		border-collapse: collapse;
		font-size: var(--fs-sm);
	}
	td {
		padding: 4px 0;
		color: var(--text-md);
		vertical-align: top;
	}
	.n {
		text-align: right;
		color: var(--text-hi);
		padding-left: 12px;
		overflow-wrap: anywhere;
	}
	.neg,
	.bad {
		color: var(--err);
	}
	.total td {
		font-weight: 700;
		color: var(--text-hi);
		border-top: 1px solid var(--line-soft);
		padding-top: 8px;
	}
	.words {
		margin-top: 8px;
		font-size: var(--fs-sm);
		color: var(--text-md);
	}
	.weak {
		color: var(--warn);
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 4px 12px;
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		overflow-wrap: anywhere;
	}
	.learned {
		margin-left: 8px;
		font-size: var(--fs-xs);
		color: var(--acc-wanted);
	}
</style>
