/** Saves a Blob as a file through a temporary link. */
export function saveBlob(blob: Blob, name: string) {
	const url = URL.createObjectURL(blob);
	const a = document.createElement('a');
	a.href = url;
	a.download = name;
	a.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export const saveJson = (data: unknown, name: string) =>
	saveBlob(new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' }), name);
