<script lang="ts">
	import { AdvancedBlock, Segmented, SettingRow, Switch, TagInput, toasts } from '@koblibs/ui';
	import { goto } from '$app/navigation';
	import { ApiError } from '#lib/api/client.js';
	import type { QualityProfile } from '#lib/api/quality.js';
	import {
		patchWant,
		scoreForWant,
		unblockRelease,
		updateWant,
		type BlockedRelease,
		type Want,
		type WatchMatch
	} from '#lib/api/wanted.js';
	import {
		dateInput,
		fromDateInput,
		fromKobbler,
		INTERVALS,
		isDirty,
		rulesKind,
		toDraft,
		toUpdate,
		type WantDraft
	} from './edit.js';
	import { scoringHref } from './links.js';
	import { derivedTerms, hasRules, MATCH_MODES } from './want.js';

	let {
		want,
		profiles,
		matches,
		onsaved
	}: { want: Want; profiles: QualityProfile[]; matches: WatchMatch[]; onsaved: (w: Want) => void } =
		$props();

	const id = $props.id();
	// svelte-ignore state_referenced_locally
	let draft = $state<WantDraft>(toDraft(want));
	let saving = $state(false);
	let releaseName = $state('');
	let scoring = $state(false);
	let showRaw = $state(false);

	// A save elsewhere (SSE, Pause) refreshes the want; keep unsaved edits, else follow it.
	// svelte-ignore state_referenced_locally
	let last = want;
	$effect(() => {
		if (want !== last && !isDirty(last, draft)) draft = toDraft(want);
		last = want;
	});

	const dirty = $derived(isDirty(want, draft));
	const autoTerms = $derived(derivedTerms(want.media_want));
	const kind = $derived(rulesKind(want));
	const rulesFor = $derived(profiles.filter((p) => p.media_kind === kind));
	const blocked = $derived<BlockedRelease[]>(
		want.excluded_releases ??
			matches
				.filter((m) => m.rejected)
				.map((m) => ({
					key: m.release_guid,
					title: m.release_title,
					reason: m.rejected_reason,
					at: m.rejected_at ?? undefined
				}))
	);

	async function save() {
		saving = true;
		try {
			onsaved(await updateWant(want.id, toUpdate(want, draft)));
			toasts.show('Saved. The next search uses these.');
		} catch (e) {
			toasts.error("Couldn't save", e);
		} finally {
			saving = false;
		}
	}

	// These fields are newer than the PATCH route on some servers, which then ignores them:
	// read the answer back rather than trusting the request.
	async function patchChecked<K extends 'upgrade_until' | 'search_interval_hours'>(
		key: K,
		value: Want[K] | null,
		label: string
	) {
		try {
			const w = await patchWant(want.id, { [key]: value });
			if (!(key in w) || (w[key] ?? null) !== (value ?? null)) {
				toasts.show(`This kobload can't change ${label} yet.`, { kind: 'error' });
				return;
			}
			onsaved(w);
			toasts.show('Saved.');
		} catch (e) {
			toasts.error("Couldn't save", e);
		}
	}

	async function unblock(b: BlockedRelease) {
		try {
			await unblockRelease(want.id, b.key);
			toasts.show(`Unblocked. We may grab ${b.title} again.`);
			onsaved({
				...want,
				excluded_releases: want.excluded_releases?.filter((x) => x.key !== b.key)
			});
		} catch (e) {
			if (e instanceof ApiError && (e.status === 404 || e.status === 405))
				toasts.show("This kobload can't unblock releases yet.", { kind: 'error' });
			else toasts.error("Couldn't unblock it", e);
		}
	}

	async function score(name?: string) {
		scoring = true;
		try {
			const { session_id } = await scoreForWant(want.id, name);
			await goto(scoringHref(session_id));
		} catch (e) {
			toasts.error("Couldn't score that", e);
		} finally {
			scoring = false;
		}
	}
</script>

<AdvancedBlock>
	<SettingRow
		label="Search terms"
		help="Kobbler sets these from the title. Add another name if releases use one."
		field="patterns"
		stack
	>
		<TagInput bind:tags={draft.patterns} label="Search terms" placeholder="Add" />
		{#if !draft.patterns.length && autoTerms.length}
			<p class="note">None set, so we search for {autoTerms.map((t) => `"${t}"`).join(', ')}.</p>
		{/if}
	</SettingRow>

	<SettingRow label="How closely names must match" field="match_mode" stack>
		<Segmented
			label="How closely names must match"
			options={MATCH_MODES}
			bind:value={draft.match_mode}
		/>
	</SettingRow>

	<SettingRow
		label="Lowest score to grab"
		help="Below this we leave it. You can still pick one yourself."
		field="min_score"
		forId="{id}-min"
		stack
	>
		<div class="range">
			<input id="{id}-min" type="range" min="0" max="100" step="5" bind:value={draft.min} />
			<b>{draft.min}</b>
		</div>
	</SettingRow>

	<SettingRow
		label="Grab automatically"
		help="Off: we only tell you what we found."
		field="auto_download"
	>
		<Switch
			checked={draft.auto_download}
			label="Grab automatically"
			onchange={(v) => (draft.auto_download = v)}
		/>
	</SettingRow>

	{#if hasRules(want.media_want)}
		<SettingRow
			label="Rules"
			help="Which releases count as good enough, and which are better."
			field="quality_profile_id"
			forId="{id}-rules"
			stack
		>
			<select id="{id}-rules" class="select" bind:value={draft.rules}>
				<option value="">Your default rules</option>
				{#each rulesFor as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
			</select>
		</SettingRow>
	{/if}

	<SettingRow
		label="Keep improving"
		help="After we have it, swap it if a better copy turns up."
		field="upgrade_allowed"
	>
		<Switch
			checked={draft.upgrade_allowed}
			label="Keep improving"
			onchange={(v) => (draft.upgrade_allowed = v)}
		/>
	</SettingRow>

	{#if dirty}
		<div class="save">
			<button class="btn btn-quiet" type="button" disabled={saving} onclick={save}>
				{saving ? 'Saving…' : 'Save changes'}
			</button>
			<button
				class="btn btn-ghost"
				type="button"
				disabled={saving}
				onclick={() => (draft = toDraft(want))}
			>
				Undo
			</button>
		</div>
	{/if}

	{#if want.upgrade_allowed}
		<SettingRow
			label="Keep improving until"
			help="Then we stop looking for better copies."
			field="upgrade_until"
			forId="{id}-until"
			stack
		>
			<input
				id="{id}-until"
				class="input"
				type="date"
				value={dateInput(want.upgrade_until)}
				onchange={(e) =>
					patchChecked('upgrade_until', fromDateInput(e.currentTarget.value), 'this date')}
			/>
		</SettingRow>
	{/if}

	<SettingRow
		label="Check every"
		help="Kobload checks more often around release day by itself."
		field="search_interval_hours"
		forId="{id}-every"
		stack
	>
		<select
			id="{id}-every"
			class="select"
			value={want.search_interval_hours != null ? String(want.search_interval_hours) : ''}
			onchange={(e) =>
				patchChecked(
					'search_interval_hours',
					e.currentTarget.value ? Number(e.currentTarget.value) : null,
					'how often we check'
				)}
		>
			{#each INTERVALS as o (o.value)}<option value={o.value}>{o.label}</option>{/each}
		</select>
	</SettingRow>

	<SettingRow
		label="Blocked releases"
		help="We never grab these for this."
		field="excluded_releases"
		stack
	>
		{#if blocked.length}
			<ul class="blocked">
				{#each blocked as b (b.key)}
					<li>
						<span class="bname">
							{b.title}{#if b.reason}<span class="muted">{b.reason}</span>{/if}
						</span>
						<button class="btn btn-ghost btn-sm" type="button" onclick={() => unblock(b)}>
							Unblock
						</button>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="note">None.</p>
		{/if}
	</SettingRow>

	<SettingRow
		label="Score a release name for this"
		help="See how a name would score against this want, step by step."
		forId="{id}-score"
		stack
	>
		<form
			class="score"
			onsubmit={(e) => {
				e.preventDefault();
				if (releaseName.trim()) void score(releaseName.trim());
			}}
		>
			<input
				id="{id}-score"
				class="input"
				placeholder="Paste a release name"
				autocomplete="off"
				spellcheck="false"
				bind:value={releaseName}
			/>
			<button class="btn btn-quiet" type="submit" disabled={scoring || !releaseName.trim()}>
				Score
			</button>
		</form>
		<button class="link" type="button" disabled={scoring} onclick={() => score()}>
			Or score the releases sites listed recently
		</button>
	</SettingRow>

	<section class="kobbler" aria-labelledby="{id}-k">
		<h4 id="{id}-k">From Kobbler</h4>
		<dl>
			{#each fromKobbler(want) as [k, v], i (i)}
				<dt>{k}</dt>
				<dd>{v}</dd>
			{/each}
			<dt>Original request</dt>
			<dd>
				<button
					class="link"
					type="button"
					aria-expanded={showRaw}
					onclick={() => (showRaw = !showRaw)}
				>
					{showRaw ? 'Hide' : 'Show as sent'}
				</button>
			</dd>
		</dl>
		{#if showRaw}
			<pre>{JSON.stringify(
					{
						media_want: want.media_want ?? null,
						match_targets: want.match_targets ?? null,
						metadata: want.metadata
					},
					null,
					2
				)}</pre>
		{/if}
	</section>
</AdvancedBlock>

<style>
	.note {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.range {
		display: flex;
		align-items: center;
		gap: var(--s3);
		width: 100%;
	}
	.range input {
		flex: 1;
		min-height: var(--hit);
		accent-color: var(--action);
	}
	.range b {
		width: 32px;
		text-align: right;
	}
	.save {
		display: flex;
		gap: var(--s2);
	}
	.blocked {
		list-style: none;
		margin: 0;
		padding: 0;
		width: 100%;
	}
	.blocked li {
		display: flex;
		align-items: center;
		gap: var(--s3);
		padding: var(--s2) var(--s3);
		border-radius: var(--r2);
		border: 1px solid var(--line-soft);
	}
	.blocked li + li {
		margin-top: var(--s2);
	}
	.bname {
		flex: 1;
		min-width: 0;
		display: grid;
		font-size: var(--fs-sm);
		overflow-wrap: anywhere;
	}
	.score {
		display: flex;
		gap: var(--s2);
		width: 100%;
	}
	.link {
		position: relative;
		min-height: 32px;
		color: var(--action);
		font-weight: 600;
		font-size: var(--fs-sm);
	}
	.link::after {
		content: '';
		position: absolute;
		inset: -6px 0;
	}
	.kobbler {
		border-top: 1px solid var(--line-soft);
		padding-top: var(--s3);
	}
	h4 {
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
		margin-bottom: var(--s2);
	}
	dl {
		display: grid;
		grid-template-columns: max-content minmax(0, 1fr);
		gap: var(--s2) var(--s4);
		margin: 0;
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
		text-transform: capitalize;
	}
	dd {
		margin: 0;
		text-align: right;
		overflow-wrap: anywhere;
	}
	pre {
		margin-top: var(--s3);
		padding: var(--s3);
		border-radius: var(--r2);
		background: var(--bg);
		font-size: var(--fs-xs);
		overflow: auto;
		max-height: 360px;
	}
</style>
