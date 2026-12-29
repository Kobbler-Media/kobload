<script lang="ts">
	import SessionLog from '#lib/troubleshoot/SessionLog.svelte';

	let { data } = $props();
</script>

<SessionLog logging={data.logging} initial={data.initial} />
