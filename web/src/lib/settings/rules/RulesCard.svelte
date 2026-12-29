<script lang="ts">
	import { clearQuery, openFromQuery } from '#lib/settings/find.svelte.js';
	import Plus from '@lucide/svelte/icons/plus';
	import { Confirm, EmptyState, SectionCard, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import {
		deleteQualityProfile,
		resetQualityProfiles,
		updateQualityProfile,
		type QualityProfile
	} from '#lib/api/quality.js';
	import ItemRow from '../ItemRow.svelte';
	import MoreMenu from '#lib/ui/MoreMenu.svelte';
	import { KIND_LABEL, groupByKind, rulesSummary } from '../rules.js';
	import RulesEditor from './RulesEditor.svelte';

	let { profiles }: { profiles: QualityProfile[] } = $props();

	const groups = $derived(groupByKind(profiles));
	let editing = $state<QualityProfile | null | undefined>(undefined);

	openFromQuery(
		() => profiles,
		(x) => (editing = x)
	);
	function close() {
		editing = undefined;
		void clearQuery();
	}
	let deleting = $state<QualityProfile | null>(null);
	let resetting = $state(false);

	async function makeDefault(p: QualityProfile) {
		try {
			await updateQualityProfile(p.id, { is_default: true });
			await invalidateAll();
			toasts.show(`${p.name} is now the default for ${KIND_LABEL[p.media_kind] ?? p.media_kind}`);
		} catch (e) {
			toasts.error("Couldn't change the default", e);
		}
	}

	async function remove(p: QualityProfile) {
		await deleteQualityProfile(p.id);
		deleting = null;
		await invalidateAll();
		toasts.show(`Deleted ${p.name}`);
	}

	async function reset() {
		await resetQualityProfiles();
		resetting = false;
		await invalidateAll();
		toasts.show('Rules are back to how they shipped');
	}
</script>

<SectionCard
	id="rules"
	title="Rules"
	help="How kobload chooses between releases of the same thing. Kobbler picks a set per want; the default covers the rest."
>
	{#snippet actions()}
		<button class="btn btn-primary btn-sm" onclick={() => (editing = null)}>
			<Plus size={16} /> Add rules
		</button>
		<MoreMenu label="More for rules">
			<button role="menuitem" class="danger" onclick={() => (resetting = true)}>
				Reset to defaults…
			</button>
		</MoreMenu>
	{/snippet}
	{#if groups.length === 0}
		<EmptyState
			title="No rules yet"
			detail="Add rules, or reset to get the built-in sets for TV and movies back."
		/>
	{/if}
	{#each groups as g (g.kind)}
		<h3 class="group">{g.label}</h3>
		{#each g.items as p (p.id)}
			<ItemRow
				title={p.name}
				sub={rulesSummary(p)}
				pill={p.is_default ? { label: 'Default', tone: 'ok' } : undefined}
				onopen={() => (editing = p)}
			>
				<MoreMenu label="More for {p.name}">
					<button role="menuitem" onclick={() => (editing = p)}>Edit</button>
					{#if !p.is_default}<button role="menuitem" onclick={() => makeDefault(p)}>
							Make default for {KIND_LABEL[p.media_kind] ?? p.media_kind}
						</button>{/if}
					<hr />
					<button role="menuitem" class="danger" onclick={() => (deleting = p)}>Delete…</button>
				</MoreMenu>
			</ItemRow>
		{/each}
	{/each}
</SectionCard>

{#if editing !== undefined}
	<RulesEditor profile={editing} onClose={close} onSaved={invalidateAll} />
{/if}
{#if deleting}
	{const p = $derived(deleting)}
	<Confirm
		title="Delete {p.name}?"
		message="Wants that use these rules go back to the default rules for {KIND_LABEL[
			p.media_kind
		] ?? p.media_kind}."
		onCancel={() => (deleting = null)}
		onConfirm={() => remove(p)}
	/>
{/if}
{#if resetting}
	<Confirm
		title="Reset rules to defaults?"
		message="Puts the built-in rule sets for TV and movies back as they shipped. Changes you made to them are lost, and rule sets you added are deleted."
		confirmLabel="Reset"
		onCancel={() => (resetting = false)}
		onConfirm={reset}
	/>
{/if}

<style>
	.group {
		margin: 16px 0 4px;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	.group:first-of-type {
		margin-top: 4px;
	}
</style>
