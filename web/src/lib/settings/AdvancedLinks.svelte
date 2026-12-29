<script lang="ts">
	import { advancedLinks } from './advanced.js';

	const items = advancedLinks();
</script>

<ul>
	{#each items as a (a.id)}
		<li>
			<a href={a.href}><span class="t">{a.title}</span><span class="s">{a.sub}</span></a>
		</li>
	{/each}
</ul>

<style>
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr));
		gap: 16px;
	}
	a {
		display: flex;
		flex-direction: column;
		gap: 4px;
		height: 100%;
		min-height: var(--hit);
		padding: 16px 20px;
		border-radius: var(--r3);
		border: 1px dashed color-mix(in srgb, var(--action) 45%, var(--line));
		color: var(--text-lo);
	}
	a:hover {
		background: var(--elev1);
	}
	.t {
		font-weight: 600;
		color: var(--text-hi);
	}
	.s {
		font-size: var(--fs-sm);
	}
</style>
