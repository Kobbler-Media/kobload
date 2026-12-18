<script lang="ts">
	let {
		name,
		rows,
		note,
		open = $bindable(false)
	}: { name: string; rows: [string, string][]; note?: string; open?: boolean } = $props();
</script>

{#if rows.length || note}
	<section class="filled" aria-label="Filled in for {name}">
		<h3>Filled in for {name}</h3>
		<dl>
			{#each rows as [k, v] (k)}
				<div>
					<dt>{k}</dt>
					<dd>{v}</dd>
				</div>
			{/each}
			{#if note}<div>
					<dt>Network</dt>
					<dd>{note}</dd>
				</div>{/if}
		</dl>
		<button type="button" class="link" aria-expanded={open} onclick={() => (open = !open)}>
			{open ? 'Hide the details' : 'Change any of these'}
		</button>
	</section>
{/if}

<style>
	.filled {
		padding: 16px;
		border-radius: var(--r2);
		border: 1px solid var(--line-soft);
		background: var(--elev2);
	}
	h3 {
		margin: 0 0 8px;
		font-family: var(--font);
		font-size: var(--fs-sm);
		font-weight: 650;
	}
	dl {
		margin: 0;
	}
	dl div {
		display: grid;
		grid-template-columns: minmax(90px, auto) 1fr;
		gap: 12px;
		padding: 10px 0;
		border-top: 1px solid var(--line-soft);
		font-size: var(--fs-sm);
	}
	dt {
		color: var(--text-lo);
	}
	dd {
		margin: 0;
		text-align: right;
		overflow-wrap: anywhere;
	}
	.link {
		background: none;
		border: 0;
		padding: 0;
		min-height: var(--hit);
		color: var(--action);
		font: inherit;
		font-size: var(--fs-sm);
		font-weight: 600;
		cursor: pointer;
	}
</style>
