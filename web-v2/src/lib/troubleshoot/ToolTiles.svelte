<script lang="ts">
	import type { Component } from 'svelte';
	import Search from '@lucide/svelte/icons/search';
	import List from '@lucide/svelte/icons/list';
	import ListChecks from '@lucide/svelte/icons/list-checks';
	import Play from '@lucide/svelte/icons/play';
	import Server from '@lucide/svelte/icons/server';
	import KeyRound from '@lucide/svelte/icons/key-round';
	import Globe from '@lucide/svelte/icons/globe';
	import Eye from '@lucide/svelte/icons/eye';
	import Code from '@lucide/svelte/icons/code';
	import type { ResolvedPathname } from '$app/types';
	import { link, route, withHash } from '#lib/shell/link.js';

	let { dev = false }: { dev?: boolean } = $props();

	type Tile = { href: ResolvedPathname; title: string; body: string; icon: Component };

	const tiles = $derived<Tile[]>([
		{
			href: link('/troubleshoot/searches'),
			title: 'Search log',
			body: 'Every search, the releases it saw, and why each won or lost.',
			icon: Search
		},
		{
			href: link('/troubleshoot/matches'),
			title: 'Found for your wants',
			body: 'Every release that matched something in Wanted, and what we did with it.',
			icon: ListChecks
		},
		{
			href: link('/troubleshoot/feeds'),
			title: 'New releases from sites',
			body: "What came in from each site's feed, and whether it matched anything.",
			icon: List
		},
		{
			href: link('/troubleshoot/streaming'),
			title: 'Streaming log',
			body: 'When Kobbler played something: the options, what we tried, how long it took.',
			icon: Play
		},
		{
			href: link('/troubleshoot/usenet'),
			title: 'Usenet engine',
			body: 'Live connections per account, what it is working on, and speeds.',
			icon: Server
		},
		{
			href: withHash(route('/settings/[section]', { section: 'downloaders' }), 'hash-index'),
			title: 'Streaming hash index',
			body: 'The torrent lookup table that makes debrid streams instant.',
			icon: KeyRound
		},
		{
			href: link('/troubleshoot/definitions'),
			title: 'Site definitions',
			body: 'The site recipes for public torrent sites, updated weekly.',
			icon: Globe
		},
		{
			href: link('/troubleshoot/names'),
			title: 'Remembered names',
			body: 'Names you taught kobload while answering questions in Wanted.',
			icon: Eye
		},
		...(dev
			? [
					{
						href: link('/troubleshoot/dev'),
						title: 'Dev tools',
						body: 'Save or clear the dev database snapshot.',
						icon: Code
					}
				]
			: [])
	]);
</script>

<section aria-labelledby="tools-title">
	<h2 id="tools-title">Look closer</h2>
	<ul>
		{#each tiles as t (t.title)}
			<li>
				<a href={t.href}>
					<t.icon size={20} aria-hidden="true" />
					<strong>{t.title}</strong>
					<span>{t.body}</span>
				</a>
			</li>
		{/each}
	</ul>
</section>

<style>
	h2 {
		font-size: var(--fs-md);
		font-weight: 700;
		margin-bottom: 16px;
	}
	ul {
		list-style: none;
		padding: 0;
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 240px), 1fr));
		gap: 16px;
	}
	a {
		display: grid;
		gap: 8px;
		height: 100%;
		padding: 18px;
		border-radius: var(--r3);
		background: var(--elev1);
		border: 1px solid var(--line-soft);
		color: var(--text-hi);
		transition: border-color 0.15s;
	}
	a:hover {
		border-color: var(--line);
	}
	a :global(svg) {
		color: var(--text-md);
	}
	strong {
		margin-top: 8px;
		font-weight: 650;
	}
	span {
		color: var(--text-lo);
		font-size: var(--fs-sm);
	}
</style>
