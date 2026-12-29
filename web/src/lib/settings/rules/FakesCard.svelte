<script lang="ts">
	import { SectionCard, SettingRow, toasts } from '@koblibs/ui';
	import { invalidateAll } from '$app/navigation';
	import { setVideoLength, type VideoLength } from '#lib/api/defaults.js';
	import { MIN_VIDEO_CHOICES, formatMinutes } from '../rules.js';

	let { length }: { length: VideoLength } = $props();

	let saving = $state(false);
	const minutes = $derived(length.min_video_minutes);
	const choices = $derived(
		MIN_VIDEO_CHOICES.includes(minutes)
			? MIN_VIDEO_CHOICES
			: [...MIN_VIDEO_CHOICES, minutes].sort((a, b) => a - b)
	);

	async function save(m: number) {
		saving = true;
		try {
			await setVideoLength({ min_video_minutes: m });
			await invalidateAll();
			toasts.show(m ? `Turns away videos under ${formatMinutes(m)}` : 'Takes videos of any length');
		} catch (e) {
			toasts.error("Couldn't save the shortest video", e);
		} finally {
			saving = false;
		}
	}
</script>

<SectionCard
	id="fakes"
	title="Fakes"
	help="An episode or film that plays under a sixth of its listed length is turned away. Specials and releases you pick yourself are not checked."
>
	<SettingRow
		label="Shortest video when no length is listed"
		help="Only for episodes and films whose length kobload wasn't told."
		field="min_video_minutes"
		forId="min-video"
	>
		<select
			id="min-video"
			class="select"
			value={String(minutes)}
			disabled={saving}
			onchange={(e) => save(Number(e.currentTarget.value))}
		>
			{#each choices as m (m)}<option value={String(m)}>
					{m ? formatMinutes(m) : 'Any length'}
				</option>{/each}
		</select>
	</SettingRow>
</SectionCard>
