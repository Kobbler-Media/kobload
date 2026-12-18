<script lang="ts">
	import { untrack } from 'svelte';
	import { EditorSheet, SecretInput, toasts } from '@koblibs/ui';
	import { createUser, updateUser, type User } from '#lib/api/users.js';

	let {
		user,
		onClose,
		onSaved
	}: { user: User | null; onClose: () => void; onSaved: () => Promise<void> } = $props();

	const u0 = untrack(() => user);
	let email = $state(u0?.email ?? '');
	let password = $state('');

	async function save() {
		const e = email.trim();
		if (!e) throw new Error('An email is needed to sign in.');
		if (!u0 && !password) throw new Error('Give them a password to sign in with.');
		if (u0)
			await updateUser(u0.id, {
				...(e !== u0.email ? { email: e } : {}),
				...(password ? { password } : {})
			});
		else await createUser({ email: e, password });
		toasts.show(u0 ? `Saved ${e}` : `${e} can sign in now`);
		await onSaved();
		onClose();
	}
</script>

<EditorSheet
	title={u0 ? u0.email : 'Invite someone'}
	subtitle={u0 ? 'Change how they sign in.' : 'Everyone who signs in can change every setting.'}
	submitLabel={u0 ? 'Save' : 'Add person'}
	busyLabel={u0 ? 'Saving…' : 'Adding…'}
	onSubmit={save}
	{onClose}
	width="480px"
	bottomSheet
>
	<label class="wide">
		Email<input class="input" type="email" autocomplete="off" bind:value={email} required />
	</label>
	<label class="wide">
		Password
		<SecretInput bind:value={password} placeholder={u0 ? 'Leave empty to keep it' : ''} />
	</label>
</EditorSheet>
