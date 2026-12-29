<script lang="ts">
	import { untrack } from 'svelte';
	import { advanced, EditorSheet, Segmented, TagInput, toasts } from '@koblibs/ui';
	import type { IndexerHandler } from '#lib/api/indexers.js';
	import { saveHandlerDefault, updateMediaType } from '#lib/api/media-types.js';
	import { DELAY_CHOICES, formatMinutes } from '../rules.js';
	import ExactMinutes from './ExactMinutes.svelte';
	import {
		TYPE_ORDER_OPTIONS,
		changedDefaults,
		typeOrderOf,
		typeOrderPatch,
		type MediaTypeRow,
		type TypeOrder
	} from './media-types.js';

	let {
		type,
		handlers,
		mainOrder,
		onClose,
		onSaved
	}: {
		type: MediaTypeRow;
		handlers: IndexerHandler[];
		mainOrder: string;
		onClose: () => void;
		onSaved: () => Promise<void>;
	} = $props();

	// A sheet edits one snapshot of the type; the page reloads it after saving.
	const t0 = untrack(() => type);
	let name = $state(t0.name);
	let order = $state<TypeOrder>(typeOrderOf(t0.protocol_priority));
	let delay = $state(t0.protocol_delay_minutes ? String(t0.protocol_delay_minutes) : '');
	const waits = DELAY_CHOICES.filter((m) => m > 0);
	const delays = $derived(
		delay === '' || waits.includes(Number(delay))
			? waits
			: [...waits, Number(delay)].sort((a, b) => a - b)
	);
	const cats = $state<Record<string, string[]>>(
		untrack(() =>
			Object.fromEntries(
				handlers.map((h) => [
					h.id,
					[...(t0.defaults.find((d) => d.handler_type === h.id)?.category_ids ?? [])]
				])
			)
		)
	);

	async function save() {
		const n = name.trim();
		if (!n) throw new Error('Give it a name.');
		await updateMediaType(type.id, { name: n, ...typeOrderPatch(order, delay) });
		for (const c of changedDefaults(type.defaults, cats)) await saveHandlerDefault(type.id, c);
		toasts.show(`Saved ${n}`);
		await onSaved();
		onClose();
	}
</script>

<EditorSheet
	title={type.name}
	subtitle="Which site categories {type.name} searches, and usenet or torrents first."
	onSubmit={save}
	{onClose}
	bottomSheet
>
	<label class="wide">Name<input class="input" bind:value={name} required /></label>
	<div class="wide field">
		<span class="lbl">Look first on</span>
		<Segmented label="Look first on" options={TYPE_ORDER_OPTIONS} bind:value={order} />
		{#if order === 'main'}<span class="help">The main order: {mainOrder}.</span>{/if}
	</div>
	{#if order !== 'main'}
		<label>
			Wait before trying the other
			<select class="select" bind:value={delay}>
				<option value="">No wait</option>
				{#each delays as m (m)}<option value={String(m)}>{formatMinutes(m)}</option>{/each}
			</select>
		</label>
		{#if advanced.on}
			<div class="field">
				<label class="lbl" for="type-minutes">Exact number of minutes</label>
				<div class="exact">
					<ExactMinutes
						id="type-minutes"
						value={Number(delay)}
						onset={(m) => (delay = m ? String(m) : '')}
					/>
				</div>
			</div>
		{/if}
	{/if}
	<div class="wide field">
		<span class="lbl">Categories it searches, per kind of site</span>
		<span class="help">
			Category numbers sites use for {type.name}. A site can override these in its own settings.
		</span>
		{#each handlers as h (h.id)}
			<div class="cat">
				<span class="handler">{h.name}</span>
				<TagInput
					label="{h.name} categories for {type.name}"
					placeholder="e.g. 5000"
					bind:tags={cats[h.id]}
				/>
			</div>
		{/each}
	</div>
</EditorSheet>

<style>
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
	.exact {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.cat {
		display: grid;
		grid-template-columns: 120px 1fr;
		align-items: center;
		gap: 12px;
		padding: 6px 0;
		border-top: 1px solid var(--line-soft);
	}
	.handler {
		font-weight: 600;
		color: var(--text-hi);
	}
	@media (max-width: 520px) {
		.cat {
			grid-template-columns: 1fr;
			gap: 4px;
		}
	}
</style>
