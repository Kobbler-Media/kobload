const SHORT = new Intl.DateTimeFormat(undefined, {
	day: 'numeric',
	month: 'short',
	hour: '2-digit',
	minute: '2-digit'
});
const CLOCK = new Intl.DateTimeFormat(undefined, {
	hour: '2-digit',
	minute: '2-digit',
	second: '2-digit'
});

export const when = (iso: string) => SHORT.format(new Date(iso));
export const clock = (iso: string) => CLOCK.format(new Date(iso));
