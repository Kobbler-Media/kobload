<script lang="ts">
	let { size = 30 }: { size?: number } = $props();
</script>

<span class="mark" style:width="{size}px" style:height="{size}px" aria-hidden="true">
	<svg
		viewBox="0 0 24 24"
		width={size * 0.6}
		height={size * 0.6}
		fill="none"
		stroke="currentColor"
		stroke-width="2.2"
		stroke-linecap="round"
		stroke-linejoin="round"
	>
		<path d="M12 3v12" /><path d="m7 10 5 5 5-5" /><path d="M5 20h14" />
	</svg>
</span>

<style>
	.mark {
		display: inline-grid;
		place-items: center;
		flex: none;
		border-radius: 30%;
		background: var(--acc-down);
		color: var(--on-action);
	}
</style>
