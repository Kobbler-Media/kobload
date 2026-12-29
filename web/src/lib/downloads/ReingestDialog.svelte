<script lang="ts">
	import { EditorSheet, toasts } from '@koblibs/ui';
	import { reingest } from '#lib/api/downloads.js';

	let { id, onDone, onClose }: { id: string; onDone?: () => void; onClose: () => void } = $props();

	let url = $state('');

	async function submit() {
		const r = await reingest(id, url.trim() || undefined);
		if (!r.success) throw new Error(r.message || "Kobbler didn't take it.");
		toasts.show(r.message || 'Sent to Kobbler again');
		onDone?.();
		onClose();
	}
</script>

<EditorSheet
	title="Send to Kobbler again"
	subtitle="Tells Kobbler the files are ready, as if the download had just finished."
	submitLabel="Send"
	busyLabel="Sending…"
	width="520px"
	bottomSheet
	onSubmit={submit}
	{onClose}
>
	<label class="field">
		<span class="lbl">Send it to a different address (optional)</span>
		<input
			class="input"
			type="url"
			bind:value={url}
			placeholder="Leave empty to use the address Kobbler gave"
		/>
		<span class="help">
			Only needed when the address Kobbler gave was wrong, for example after Kobbler moved.
		</span>
	</label>
</EditorSheet>

<style>
	.field {
		display: grid;
		gap: 6px;
	}
	.lbl {
		font-weight: 600;
	}
	.help {
		font-size: var(--fs-sm);
		color: var(--text-lo);
	}
</style>
