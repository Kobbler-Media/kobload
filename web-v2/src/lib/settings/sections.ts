export const SETTINGS_SECTIONS = {
	sources: 'Where we look',
	downloaders: 'How we download',
	rules: 'What we pick',
	connections: 'Connections',
	'watch-folders': 'Watch folders',
	'ai-matcher': 'AI matcher',
	advanced: 'Advanced'
} as const;

export type SettingsSection = keyof typeof SETTINGS_SECTIONS;

/** The two sections served by routes/(app)/settings/[section]; the rest have pages of their own. */
export type ProviderSection = 'sources' | 'downloaders';
export const isProviderSection = (s: string): s is ProviderSection =>
	s === 'sources' || s === 'downloaders';
