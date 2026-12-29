<script lang="ts">
	import { SecretInput, Switch } from '@koblibs/ui';
	import Field from './Field.svelte';

	export type DynField = {
		label: string;
		type: string;
		options?: Record<string, string> | null;
		help?: string | null;
		help_url?: string;
		placeholder?: string;
	};

	let {
		field,
		value,
		onchange
	}: { field: DynField; value: string; onchange: (v: string) => void } = $props();
	const id = $props.id();
	const secret = $derived(field.type === 'password');
</script>

{#if field.type === 'checkbox'}
	<div class="check">
		<span class="text">
			<span class="label">{field.label}</span>
			{#if field.help}<span class="help">{field.help}</span>{/if}
		</span>
		<Switch
			checked={value === 'true'}
			label={field.label}
			onchange={(v) => onchange(v ? 'true' : 'false')}
		/>
	</div>
{:else}
	<Field label={field.label} forId={id}>
		{#if field.type === 'select' && field.options}
			<select {id} class="select" {value} onchange={(e) => onchange(e.currentTarget.value)}>
				<option value="">Pick one</option>
				{#each Object.entries(field.options) as [v, l] (v)}<option value={v}>{l}</option>{/each}
			</select>
		{:else if secret}
			<SecretInput {id} {value} placeholder={field.placeholder ?? ''} oninput={onchange} />
		{:else}
			<input
				{id}
				class="input"
				{value}
				placeholder={field.placeholder ?? ''}
				autocomplete="off"
				oninput={(e) => onchange(e.currentTarget.value)}
			/>
		{/if}
		{#snippet help()}
			{#if field.help}{field.help}{/if}
			{#if field.help_url}<a href={field.help_url} target="_blank" rel="external noreferrer">
					Open the site
				</a>{/if}
		{/snippet}
	</Field>
{/if}

<style>
	.check {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		min-height: var(--hit);
		grid-column: 1 / -1;
	}
	.text {
		display: flex;
		flex-direction: column;
		gap: 2px;
	}
	.label {
		font-size: var(--fs-sm);
		font-weight: 600;
	}
	.help {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
</style>
