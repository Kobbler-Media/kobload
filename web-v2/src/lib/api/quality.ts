import { del, get, patch, post } from './client.js';

export type QualityProfile = {
	id: string;
	name: string;
	media_kind: string;
	min_resolution: string | null;
	max_resolution: string | null;
	preferred_sources: string[];
	preferred_codecs: string[];
	preferred_audio: string[];
	preferred_languages: string[];
	rejected_sources: string[];
	rejected_languages: string[];
	rejected_terms: string[];
	reject_hardcoded_subs: boolean;
	use_trash_filters: boolean;
	reject_remux: boolean;
	upgrade_cutoff_score: number | null;
	target_gb_per_hour: number | null;
	is_default: boolean;
	created_at: string;
	updated_at: string;
};

export type QualityProfileInput = Omit<QualityProfile, 'id' | 'created_at' | 'updated_at'>;

export const listQualityProfiles = () => get<QualityProfile[]>('/api/v1/admin/quality-profiles');
export const createQualityProfile = (
	body: Partial<QualityProfileInput> & { name: string; media_kind: string }
) => post<QualityProfile>('/api/v1/admin/quality-profiles', body);
export const updateQualityProfile = (id: string, body: Partial<QualityProfileInput>) =>
	patch<void>(`/api/v1/admin/quality-profiles/${id}`, body);
export const deleteQualityProfile = (id: string) =>
	del<void>(`/api/v1/admin/quality-profiles/${id}`);
export const resetQualityProfiles = () =>
	post<QualityProfile[]>('/api/v1/admin/quality-profiles/reset');
