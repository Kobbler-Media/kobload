import { listQualityProfiles } from '#lib/api/quality.js';
import { listReview } from '#lib/api/review.js';
import { listWanted } from '#lib/api/wanted.js';
import { maybe, must } from '#lib/api/load.js';

export const load = async () => {
	const [first, review, profiles] = await Promise.all([
		must(listWanted({ limit: 100 })),
		maybe(listReview()),
		maybe(listQualityProfiles())
	]);
	return { first, review: review?.items ?? [], profiles: profiles ?? [] };
};
