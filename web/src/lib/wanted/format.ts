const DAY = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short' });
const DAY_YEAR = new Intl.DateTimeFormat('en-GB', {
	day: 'numeric',
	month: 'short',
	year: 'numeric'
});

/** "16 Nov", or "16 Jan 2027" outside the current year. */
export function shortDate(iso: string, now = new Date()): string {
	const d = new Date(iso);
	return (d.getFullYear() === now.getFullYear() ? DAY : DAY_YEAR).format(d);
}
