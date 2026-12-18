import { link, route } from '#lib/shell/link.js';

export const searchLogHref = (wantId: string) => link('/troubleshoot/searches', { want: wantId });
export const scoringHref = (session: string) =>
	route('/troubleshoot/searches/[id]', { id: session });
