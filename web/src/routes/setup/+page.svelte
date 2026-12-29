<script lang="ts">
	import { untrack } from 'svelte';
	import { goto, refreshAll } from '$app/navigation';
	import { asset } from '$app/paths';
	import Check from '@lucide/svelte/icons/check';
	import Plus from '@lucide/svelte/icons/plus';
	import { ChipSelect, copyText, ProviderGrid, StatusPill, toasts } from '@koblibs/ui';
	import { setupPublicTrackers } from '#lib/api/debrid.js';
	import { createApiKey } from '#lib/api/keys.js';
	import { updateQualityProfile } from '#lib/api/quality.js';
	import { clientPill, clientSub } from '#lib/settings/providers/client.js';
	import ClientSheet from '#lib/settings/providers/ClientSheet.svelte';
	import { debridPill, debridSub, needsKey } from '#lib/settings/providers/debrid.js';
	import DebridSheet from '#lib/settings/providers/DebridSheet.svelte';
	import { indexerPill, indexerSub, visibleIndexers } from '#lib/settings/providers/indexer.js';
	import IndexerSheet from '#lib/settings/providers/IndexerSheet.svelte';
	import SabImport from '#lib/settings/providers/SabImport.svelte';
	import { usenetPill, usenetSub } from '#lib/settings/providers/usenet.js';
	import UsenetSheet from '#lib/settings/providers/UsenetSheet.svelte';
	import { kobblerKey } from '#lib/settings/connections/connections.js';
	import {
		done,
		firstOpen,
		STEPS,
		TASTES,
		tasteOf,
		tastePatches,
		waysFrom,
		type Taste,
		type Way
	} from '#lib/setup/steps.js';
	import { link } from '#lib/shell/link.js';
	import { pill } from '#lib/ui/tone.js';

	let { data } = $props();

	const have = $derived({
		servers: data.servers.length,
		debrid: data.debrid,
		torrentApps: data.clients.filter((c) => c.protocol === 'torrent' && c.client_type !== 'debrid')
			.length,
		indexers: visibleIndexers(data.indexers).length,
		keys: data.keys,
		tasteChosen: false
	});

	let ways = $state<Way[]>(untrack(() => waysFrom({ ...have })));
	let taste = $state<string | undefined>(untrack(() => tasteOf(data.profiles)));
	const ticks = $derived(done({ ...have, tasteChosen: !!taste }, ways));
	let step = $state(untrack(() => firstOpen(ticks)));
	let sheet = $state<'usenet' | 'debrid' | 'app' | 'search' | null>(null);
	let newKey = $state<string | null>(null);
	let busy = $state(false);

	const kobbler = $derived(kobblerKey(data.keys));
	const sab = $derived(data.clients.filter((c) => c.client_type === 'sabnzbd'));
	const torrentApps = $derived(data.clients.filter((c) => c.protocol === 'torrent'));
	const usenetApps = $derived(data.clients.filter((c) => c.protocol === 'usenet'));
	const address = typeof location !== 'undefined' ? location.origin : '';

	const WAYS = [
		{ value: 'usenet', label: 'Usenet' },
		{ value: 'torrents', label: 'Torrents' },
		{ value: 'debrid', label: 'Debrid (Real-Debrid and others)' }
	];

	const waysSentence = $derived.by(() => {
		const names = ways.map((w) =>
			w === 'usenet' ? 'usenet' : w === 'torrents' ? 'torrents' : 'a debrid service'
		);
		if (!names.length) return 'Pick at least one way in the first step.';
		return `You said you use ${names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0]}.`;
	});

	async function saved() {
		sheet = null;
		await refreshAll();
	}

	async function makeKey() {
		busy = true;
		try {
			newKey = (await createApiKey('Kobbler')).key;
			await refreshAll();
		} catch (e) {
			toasts.error("Couldn't make a key", e);
		} finally {
			busy = false;
		}
	}

	async function trackers() {
		try {
			const r = await setupPublicTrackers();
			toasts.show(
				r.created
					? `Added ${r.created} public torrent sites for streaming`
					: 'The public torrent sites were already there'
			);
			await refreshAll();
		} catch (e) {
			toasts.error("Couldn't add the public torrent sites", e);
		}
	}

	async function next() {
		if (step < STEPS.length - 1) {
			step += 1;
			return;
		}
		busy = true;
		try {
			if (taste)
				for (const p of tastePatches(data.profiles, taste as Taste))
					await updateQualityProfile(p.id, p.body);
			toasts.show("You're set up. kobload starts looking straight away.");
			await goto(link('/'));
		} catch (e) {
			toasts.error("Couldn't save your picture choice", e);
		} finally {
			busy = false;
		}
	}
</script>

<svelte:head><title>Set up · kobload</title></svelte:head>

<div class="setup">
	<aside class="rail">
		<div class="brand"><img src={asset('brand.svg')} alt="" width="28" height="28" /> kobload</div>
		<h1>Let's get you set up</h1>
		<p class="muted">About five minutes. You can change all of it later in Settings.</p>
		<ol>
			{#each STEPS as s, i (s.id)}
				<li>
					<button
						type="button"
						class={{ current: i === step }}
						aria-current={i === step ? 'step' : undefined}
						onclick={() => (step = i)}
					>
						<span class={['num', { ok: ticks[s.id] && i !== step }]}>
							{#if ticks[s.id] && i !== step}<Check size={14} aria-label="Done" />{:else}{i +
									1}{/if}
						</span>
						<span class="txt"><span class="t">{s.title}</span><span class="s">{s.sub}</span></span>
					</button>
				</li>
			{/each}
		</ol>
		<p class="foot">
			Installed with the kobbler installer? Steps it already did are ticked for you.
		</p>
	</aside>

	<main class="body">
		<p class="eyebrow">Step {step + 1} of {STEPS.length}</p>

		{#if STEPS[step].id === 'ways'}
			<h2>How do you get things?</h2>
			<p class="lead">Pick every way you use. kobload asks only for the accounts these need.</p>
			<ChipSelect options={WAYS} bind:value={ways} label="Ways you get things" />
		{:else if STEPS[step].id === 'accounts'}
			<h2>Sign in to your accounts</h2>
			<p class="lead">
				{waysSentence} Pick your provider and we'll fill in the rest. Add more than one if you have them.
			</p>
			<div class="cards">
				{#if ways.includes('usenet')}
					{#each data.servers as s (s.id)}
						<div class="acct">
							<div><b>{s.name}</b><span>{usenetSub(s, data.servers)}</span></div>
							<StatusPill {...pill(usenetPill(s))} />
						</div>
					{/each}
					<button type="button" class="add" onclick={() => (sheet = 'usenet')}>
						<Plus size={18} aria-hidden="true" />
						{data.servers.length ? 'Add another usenet account' : 'Add your usenet account'}
					</button>
					{#if !usenetApps.length}
						<button type="button" class="add" onclick={() => (sheet = 'app')}>
							<Plus size={18} aria-hidden="true" /> Turn on the built-in usenet engine
						</button>
					{/if}
				{/if}
				{#if ways.includes('debrid')}
					{#each data.debrid.filter((p) => needsKey(p.provider_type)) as p (p.id)}
						<div class="acct">
							<div><b>{p.name}</b><span>{debridSub(p)}</span></div>
							<StatusPill {...pill(debridPill(p))} />
						</div>
					{/each}
					<button type="button" class="add" onclick={() => (sheet = 'debrid')}>
						<Plus size={18} aria-hidden="true" /> Add a debrid service
					</button>
				{/if}
				{#if ways.includes('torrents')}
					{#each torrentApps as c (c.id)}
						<div class="acct">
							<div><b>{c.name}</b><span>{clientSub(c, data.clientTypes)}</span></div>
							<StatusPill {...pill(clientPill(c))} />
						</div>
					{/each}
					<button type="button" class="add" onclick={() => (sheet = 'app')}>
						<Plus size={18} aria-hidden="true" /> Add your torrent app
					</button>
				{/if}
			</div>
			{#each sab as c (c.id)}<div class="offer">
					<SabImport client={c} onDone={() => void refreshAll()} />
				</div>{/each}
		{:else if STEPS[step].id === 'search'}
			<h2>Where should we search?</h2>
			<p class="lead">
				Add the usenet indexes and torrent sites you're a member of. Most only need your API key.
			</p>
			<div class="cards">
				{#each visibleIndexers(data.indexers) as x (x.id)}
					<div class="acct">
						<div><b>{x.name}</b><span>{indexerSub(x)}</span></div>
						<StatusPill {...pill(indexerPill(x))} />
					</div>
				{/each}
				<button type="button" class="add" onclick={() => (sheet = 'search')}>
					<Plus size={18} aria-hidden="true" /> Add a place to search
				</button>
				{#if ways.includes('debrid')}
					<button type="button" class="add" onclick={trackers}>
						<Plus size={18} aria-hidden="true" /> Add the public torrent sites for streaming
					</button>
				{/if}
			</div>
		{:else if STEPS[step].id === 'kobbler'}
			<h2>Connect Kobbler</h2>
			<p class="lead">
				Kobbler asks kobload for things and hears back when they're ready. It needs a key for that.
			</p>
			{#if newKey}
				<div class="key">
					<p>
						In Kobbler, open Settings, then Downloads, and paste these. The key is only shown this
						once.
					</p>
					<dl>
						<div>
							<dt>kobload address</dt>
							<dd><code>{address}</code></dd>
						</div>
						<div>
							<dt>API key</dt>
							<dd><code>{newKey}</code></dd>
						</div>
					</dl>
					<button
						type="button"
						class="btn btn-quiet btn-sm"
						onclick={() => newKey && copyText(newKey, 'Copied the key')}
					>
						Copy the key
					</button>
				</div>
			{:else if kobbler}
				<div class="acct">
					<div>
						<b>{kobbler.name}</b>
						<span>
							{kobbler.last_used_at
								? `Kobbler last got in touch ${new Date(kobbler.last_used_at).toLocaleString()}`
								: "Made, but Kobbler hasn't used it yet"}
						</span>
					</div>
					<StatusPill
						{...pill(
							kobbler.last_used_at
								? { label: 'Connected', tone: 'ok' }
								: { label: 'Waiting', tone: 'warn' }
						)}
					/>
				</div>
				<p class="muted">Lost the key? Make a new one and paste it into Kobbler.</p>
				<div>
					<button type="button" class="btn btn-quiet" disabled={busy} onclick={makeKey}>
						Make a new key
					</button>
				</div>
			{:else}
				<div>
					<button type="button" class="btn btn-quiet" disabled={busy} onclick={makeKey}>
						{busy ? 'Making it…' : 'Make a key for Kobbler'}
					</button>
				</div>
			{/if}
		{:else}
			<h2>What do you like?</h2>
			<p class="lead">How good should movies and TV look? You can fine-tune the rules later.</p>
			<ProviderGrid
				items={TASTES.map((t) => ({ id: t.value, name: t.label, sub: t.sub }))}
				bind:value={taste}
				label="Picture quality"
				other={null}
			/>
		{/if}

		<div class="nav">
			{#if step > 0}<button type="button" class="btn btn-ghost" onclick={() => (step -= 1)}>
					Back
				</button>{/if}
			<button type="button" class="btn btn-primary" disabled={busy} onclick={next}>
				{step === STEPS.length - 1 ? 'Finish' : 'Continue'}
			</button>
			<a class="skip" href={link('/settings')}>Skip setup, I'll do it in Settings</a>
		</div>
	</main>
</div>

{#if sheet === 'usenet'}
	<UsenetSheet servers={data.servers} onClose={() => (sheet = null)} onSaved={saved} />
{:else if sheet === 'debrid'}
	<DebridSheet onClose={() => (sheet = null)} onSaved={saved} />
{:else if sheet === 'app'}
	<ClientSheet clients={data.clients} onClose={() => (sheet = null)} onSaved={saved} />
{:else if sheet === 'search'}
	<IndexerSheet onClose={() => (sheet = null)} onSaved={saved} />
{/if}

<style>
	.setup {
		display: grid;
		grid-template-columns: 320px minmax(0, 1fr);
		min-height: 100dvh;
	}
	.rail {
		display: flex;
		flex-direction: column;
		gap: 12px;
		padding: 40px 32px;
		border-right: 1px solid var(--line-soft);
		background: var(--elev1);
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 8px;
		font-family: var(--font-display);
		font-weight: 700;
		font-size: var(--fs-lg);
		margin-bottom: 24px;
	}
	.rail h1 {
		font-size: var(--fs-xl);
		margin: 0;
	}
	ol {
		list-style: none;
		margin: 24px 0 0;
		padding: 0;
		display: flex;
		flex-direction: column;
		gap: 4px;
	}
	ol button {
		display: flex;
		align-items: center;
		gap: 14px;
		width: 100%;
		min-height: 60px;
		padding: 8px 12px;
		border-radius: var(--r2);
		border: 0;
		background: none;
		color: inherit;
		text-align: left;
		font: inherit;
		cursor: pointer;
	}
	ol button.current {
		background: var(--elev2);
	}
	.num {
		flex: none;
		display: grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 50%;
		background: var(--elev3);
		font-size: var(--fs-sm);
		font-weight: 700;
	}
	.current .num {
		background: var(--action);
		color: var(--on-action);
	}
	.num.ok {
		background: color-mix(in srgb, var(--ok) 20%, transparent);
		color: var(--ok);
	}
	.txt {
		display: flex;
		flex-direction: column;
	}
	.t {
		font-weight: 600;
	}
	.s {
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.foot {
		margin-top: auto;
		font-size: var(--fs-xs);
		color: var(--text-lo);
	}
	.body {
		display: flex;
		flex-direction: column;
		gap: 16px;
		padding: 48px clamp(20px, 5vw, 56px);
		max-width: 1000px;
	}
	.eyebrow {
		margin: 0;
		font-size: var(--fs-xs);
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--text-lo);
	}
	h2 {
		margin: 0;
		font-size: var(--fs-2xl);
	}
	.lead {
		margin: 0 0 8px;
		color: var(--text-md);
		max-width: 62ch;
	}
	.cards {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr));
		gap: 16px;
	}
	.acct {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: 12px;
		padding: 16px 20px;
		border-radius: var(--r3);
		border: 1px solid var(--line-soft);
		background: var(--elev1);
	}
	.acct div {
		display: flex;
		flex-direction: column;
		gap: 2px;
		min-width: 0;
	}
	.acct span {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
	.add {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 64px;
		padding: 16px 20px;
		border-radius: var(--r3);
		border: 1px dashed var(--line);
		background: none;
		color: var(--text-hi);
		font: inherit;
		font-weight: 600;
		cursor: pointer;
		text-align: left;
	}
	.add:hover {
		background: var(--elev1);
	}
	.offer {
		margin-top: 8px;
	}
	.key {
		padding: 20px;
		border-radius: var(--r3);
		border: 1px solid var(--line-soft);
		background: var(--elev1);
		display: flex;
		flex-direction: column;
		gap: 12px;
		align-items: flex-start;
	}
	.key p {
		margin: 0;
	}
	dl {
		margin: 0;
		width: 100%;
	}
	dl div {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 16px;
		padding: 6px 0;
	}
	dt {
		color: var(--text-lo);
		min-width: 140px;
	}
	dd {
		margin: 0;
		overflow-wrap: anywhere;
		min-width: 0;
	}
	.nav {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
		margin-top: 24px;
	}
	.skip {
		margin-left: auto;
		color: var(--text-lo);
		font-weight: 600;
		min-height: var(--hit);
		display: inline-flex;
		align-items: center;
	}
	@media (max-width: 900px) {
		.setup {
			grid-template-columns: 1fr;
		}
		.rail {
			border-right: 0;
			border-bottom: 1px solid var(--line-soft);
			padding: 24px 16px;
		}
		.brand {
			margin-bottom: 8px;
		}
		ol {
			margin-top: 8px;
		}
		.foot {
			display: none;
		}
		.body {
			padding: 24px 16px 40px;
		}
		.skip {
			margin-left: 0;
			flex-basis: 100%;
		}
	}
</style>
