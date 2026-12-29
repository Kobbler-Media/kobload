<script lang="ts">
	import SessionLog from '#lib/troubleshoot/SessionLog.svelte';

	let { data } = $props();
</script>

<SessionLog feeds logging={data.logging} initial={data.initial} />
