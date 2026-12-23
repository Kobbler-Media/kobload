<script lang="ts">
	import {
		AdvancedBlock,
		Confirm,
		EditorSheet,
		Segmented,
		Switch,
		TagInput,
		advanced,
		toasts
	} from '@koblibs/ui';
	import {
		createQualityProfile,
		deleteQualityProfile,
		updateQualityProfile,
		type QualityProfile,
		type QualityProfileInput
	} from '#lib/api/quality.js';
	import ChoiceChips from '../ChoiceChips.svelte';
	import {
		AUDIO,
		CODECS,
		KIND_LABEL,
		LANGUAGES,
		NEVER_TAKE,
		RESOLUTIONS,
		SOURCES,
		fromNeverTake,
		neverTake,
		parseTarget,
		pictureOf,
		pictureOptions,
		pictureToMax,
		setCinema,
		skipsCinema,
		targetExample,
		withValues
	} from '../rules.js';
	import { ChipSelect } from '@koblibs/ui';
	import { untrack } from 'svelte';

	let {
		profile,
		onClose,
		onSaved
	}: { profile: QualityProfile | null; onClose: () => void; onSaved: () => Promise<void> } =
		$props();

	const blank: QualityProfileInput = {
		name: '',
		media_kind: 'movie',
		min_resolution: null,
		max_resolution: '1080p',
		preferred_sources: [],
		preferred_codecs: [],
		preferred_audio: [],
		preferred_languages: ['english'],
		rejected_sources: ['cam', 'ts', 'telecine'],
		rejected_languages: [],
		rejected_terms: [],
		reject_hardcoded_subs: true,
		use_trash_filters: true,
		reject_remux: false,
		upgrade_cutoff_score: null,
		target_gb_per_hour: null,
		is_default: false
	};

	const start = (): QualityProfileInput => {
		if (!profile) return $state.snapshot(blank);
		const { id: _id, created_at: _c, updated_at: _u, ...rest } = profile;
		// The profile arrives as a $state proxy, which structuredClone can't copy.
		return $state.snapshot(rest);
	};

	const d = $state(untrack(start));
	const startCutoff = () =>
		profile?.upgrade_cutoff_score == null ? '' : String(profile.upgrade_cutoff_score);
	let cutoff = $state(untrack(startCutoff));
	let target = $state<string | number | null>(untrack(() => profile?.target_gb_per_hour ?? null));
	let never = $state(neverTake(d));
	let deleting = $state(false);

	const kinds = [
		{ value: 'tv', label: 'TV' },
		{ value: 'movie', label: 'Movies' }
	];
	const kindOptions = $derived(withValues(kinds, [d.media_kind]));
	const kindWord = $derived(KIND_LABEL[d.media_kind] ?? d.media_kind);

	function setNever(v: string[]) {
		never = v;
		Object.assign(d, fromNeverTake(v));
	}

	function setSkipCinema(on: boolean) {
		d.rejected_sources = setCinema(d.rejected_sources, on);
		never = neverTake(d);
	}

	async function save() {
		const name = d.name.trim();
		if (!name) throw new Error('Give these rules a name.');
		const score = cutoff.trim() === '' ? null : Number(cutoff);
		if (score !== null && (!Number.isFinite(score) || score < 0))
			throw new Error('The score to stop improving at has to be a number, 0 or more.');
		const body = {
			...d,
			name,
			upgrade_cutoff_score: score,
			target_gb_per_hour: parseTarget(target)
		};
		if (profile) await updateQualityProfile(profile.id, body);
		else await createQualityProfile(body);
		toasts.show(profile ? `Saved ${name}` : `Added ${name}`);
		await onSaved();
		onClose();
	}

	async function remove() {
		if (!profile) return;
		await deleteQualityProfile(profile.id);
		toasts.show(`Deleted ${profile.name}`);
		deleting = false;
		await onSaved();
		onClose();
	}
</script>

<EditorSheet
	title={profile ? profile.name : 'New rules'}
	subtitle="Rules for choosing between {kindWord} releases.{d.is_default
		? ` Default for ${kindWord}.`
		: ''}"
	submitLabel={profile ? 'Save' : 'Add rules'}
	busyLabel={profile ? 'Saving…' : 'Adding…'}
	onSubmit={save}
	{onClose}
	bottomSheet
>
	{#snippet headerAside()}
		<label class="adv">
			<span>Advanced</span><Switch
				checked={advanced.on}
				label="Show advanced rules"
				onchange={(v) => advanced.set(v)}
			/>
		</label>
	{/snippet}
	{#snippet footerStart()}
		{#if profile}<button
				type="button"
				class="btn btn-quiet danger"
				onclick={() => (deleting = true)}
			>
				Delete these rules
			</button>{/if}
	{/snippet}

	<label class="wide">
		Name<input class="input" bind:value={d.name} required placeholder="Movies 1080p" />
	</label>
	{#if !profile}
		<div class="wide field">
			<span class="lbl">For</span>
			<Segmented label="What these rules are for" options={kindOptions} bind:value={d.media_kind} />
		</div>
	{/if}
	<div class="wide field">
		<span class="lbl">Picture</span>
		<Segmented
			label="Picture"
			options={pictureOptions(d.max_resolution)}
			value={pictureOf(d)}
			onchange={(v) => (d.max_resolution = pictureToMax(v))}
		/>
		<span class="help">
			The best picture we go for. We still take lower if nothing better turns up, and swap it later.
		</span>
	</div>
	<label class="wide">
		Size to aim for (GB an hour)
		<input
			class="input score"
			type="number"
			inputmode="decimal"
			min="0"
			step="any"
			bind:value={target}
			placeholder="Any size"
		/>
		<span class="help">
			{targetExample(target, d.media_kind)} For slower internet: we pick the best release around this
			size, and if none fits, the smallest. Leave it empty if size doesn't matter.
		</span>
	</label>
	<div class="wide toggle">
		<div>
			<span class="name">Skip cinema recordings</span><span class="help">CAM, TS, telecine</span>
		</div>
		<Switch
			checked={skipsCinema(d.rejected_sources)}
			label="Skip cinema recordings"
			onchange={setSkipCinema}
		/>
	</div>
	<div class="wide toggle">
		<div>
			<span class="name">Default for {kindWord}</span><span class="help">
				Used when Kobbler asks without naming rules.
			</span>
		</div>
		<Switch
			checked={d.is_default}
			label="Default for {kindWord}"
			onchange={(v) => (d.is_default = v)}
		/>
	</div>

	<div class="wide">
		<AdvancedBlock>
			<div class="adv-grid">
				{#if profile}
					<div class="wide field">
						<span class="lbl">For</span>
						<Segmented
							label="What these rules are for"
							options={kindOptions}
							bind:value={d.media_kind}
						/>
					</div>
				{/if}
				<label>
					Lowest picture
					<select
						class="select"
						value={d.min_resolution ?? ''}
						onchange={(e) => (d.min_resolution = e.currentTarget.value || null)}
					>
						<option value="">No lower limit</option>
						{#each withValues(RESOLUTIONS, d.min_resolution ? [d.min_resolution] : []) as r (r.value)}<option
								value={r.value}
							>
								{r.label}
							</option>{/each}
					</select>
				</label>
				<label>
					Highest picture
					<select
						class="select"
						value={d.max_resolution ?? ''}
						onchange={(e) => (d.max_resolution = e.currentTarget.value || null)}
					>
						<option value="">No upper limit</option>
						{#each withValues(RESOLUTIONS, d.max_resolution ? [d.max_resolution] : []) as r (r.value)}<option
								value={r.value}
							>
								{r.label}
							</option>{/each}
					</select>
				</label>
				<div class="wide field">
					<span class="lbl">Preferred sources</span><ChoiceChips
						label="Preferred sources"
						options={SOURCES}
						bind:value={d.preferred_sources}
					/>
				</div>
				<div class="wide field">
					<span class="lbl">Preferred video</span><ChoiceChips
						label="Preferred video"
						options={CODECS}
						bind:value={d.preferred_codecs}
					/>
				</div>
				<div class="wide field">
					<span class="lbl">Preferred sound</span><ChoiceChips
						label="Preferred sound"
						options={AUDIO}
						bind:value={d.preferred_audio}
					/>
				</div>
				<div class="wide field">
					<span class="lbl">Languages</span><ChoiceChips
						label="Languages"
						options={LANGUAGES}
						bind:value={d.preferred_languages}
					/>
				</div>
				<div class="wide field">
					<span class="lbl">Never take</span>
					<ChipSelect
						label="Never take"
						options={withValues(NEVER_TAKE, never)}
						value={never}
						onchange={setNever}
					/>
				</div>
				<div class="wide field">
					<span class="lbl">Languages to turn down</span><ChoiceChips
						label="Languages to turn down"
						options={LANGUAGES}
						bind:value={d.rejected_languages}
					/>
				</div>
				<div class="wide field">
					<span class="lbl">Words that rule a release out</span>
					<TagInput
						label="Words that rule a release out"
						placeholder="e.g. dubbed, sample"
						bind:tags={d.rejected_terms}
					/>
				</div>
				<label class="wide">
					Stop improving at score
					<input
						class="input score"
						type="number"
						inputmode="decimal"
						min="0"
						step="any"
						bind:value={cutoff}
						placeholder="Keep improving"
					/>
					<span class="help">
						Once a copy scores this much, we stop looking for better. Scores aren't percentages:
						they run from about 0 to 1.3, and 1.0 is roughly a complete 1080p web release that fits
						these rules. Leave it empty to keep improving for the whole upgrade window.
					</span>
				</label>
				<div class="wide toggle">
					<div>
						<span class="name">Community filters (TRaSH)</span><span class="help">
							Known bad groups and naming tricks
						</span>
					</div>
					<Switch
						checked={d.use_trash_filters}
						label="Community filters (TRaSH)"
						onchange={(v) => (d.use_trash_filters = v)}
					/>
				</div>
			</div>
		</AdvancedBlock>
	</div>
</EditorSheet>

{#if deleting && profile}
	<Confirm
		title="Delete {profile.name}?"
		message="Wants that use these rules go back to the default rules for {kindWord}."
		onCancel={() => (deleting = false)}
		onConfirm={remove}
	/>
{/if}

<style>
	.adv {
		display: flex;
		align-items: center;
		gap: 10px;
		font-weight: 600;
		color: var(--text-md);
	}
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
	.toggle {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
	}
	.toggle > div {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}
	.name {
		font-weight: 600;
		color: var(--text-hi);
	}
	.adv-grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr));
		gap: 14px 16px;
	}
	.adv-grid label {
		display: flex;
		flex-direction: column;
		gap: 6px;
		font-size: var(--fs-sm);
		color: var(--text-lo);
		min-width: 0;
	}
	.adv-grid .wide {
		grid-column: 1 / -1;
	}
	.score {
		max-width: 160px;
	}
	.danger {
		color: var(--err);
	}
</style>
