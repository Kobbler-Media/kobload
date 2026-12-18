import type { Component } from 'svelte';
import Download from '@lucide/svelte/icons/download';
import House from '@lucide/svelte/icons/house';
import Play from '@lucide/svelte/icons/play';
import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal';
import Target from '@lucide/svelte/icons/target';
import Wrench from '@lucide/svelte/icons/wrench';
import type { StaticRoute } from './link.js';

export interface NavItem {
	href: StaticRoute;
	label: string;
	icon: Component;
	/** Shows the Wanted badge. */
	counted?: boolean;
}

export const mainNav: NavItem[] = [
	{ href: '/', label: 'Home', icon: House },
	{ href: '/downloads', label: 'Downloads', icon: Download },
	{ href: '/streaming', label: 'Streaming', icon: Play },
	{ href: '/wanted', label: 'Wanted', icon: Target, counted: true }
];

export const footNav: NavItem[] = [
	{ href: '/settings', label: 'Settings', icon: SlidersHorizontal },
	{ href: '/troubleshoot', label: 'Troubleshoot', icon: Wrench }
];
