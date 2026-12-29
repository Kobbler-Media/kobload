<script lang="ts">
	import { asset } from '$app/paths';

	let { size = 30 }: { size?: number } = $props();
</script>

<img src={asset('brand.png')} width={size} height={size} alt="" />

<style>
	img {
		flex: none;
	}
</style>
