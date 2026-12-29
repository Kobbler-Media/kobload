<script lang="ts">
	import { onMount, untrack } from 'svelte';
	import SearchIcon from '@lucide/svelte/icons/search';
	import { link } from '#lib/shell/link.js';
	import ToolHead from '#lib/troubleshoot/ToolHead.svelte';
	import FoundList from '#lib/wanted/FoundList.svelte';
	import { MatchList } from '#lib/wanted/matches.svelte.js';

	let { data } = $props();

	const list = new MatchList(untrack(() => data.first));
	onMount(list.follow);

	let timer: ReturnType<typeof setTimeout> | undefined;
	function onsearch() {
		clearTimeout(timer);
		timer = setTimeout(() => void list.reload(), 300);
	}
</script>

<div class="page">
	<ToolHead
		back={link('/troubleshoot')}
		title="Found for your wants"
		sub="Every release that matched something in Wanted, newest first, and what we did with it."
	/>

	<div class="list-tools">
		<label class="list-search">
			<SearchIcon size={18} aria-hidden="true" />
			<span class="sr-only">Search releases</span>
			<input
				class="input"
				type="search"
				placeholder="Release name"
				bind:value={list.search}
				oninput={onsearch}
			/>
		</label>
	</div>

	<FoundList {list} />
</div>

<style>
	.list-tools {
		margin-bottom: 20px;
	}
</style>
