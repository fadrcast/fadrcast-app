// SPDX-License-Identifier: AGPL-3.0-only
import type { Category, Track } from './api';

const two = (n: number) => String(n).padStart(2, '0');

/** 3:07, or 1:02:09. */
export function clock(seconds: number): string {
	const total = Math.max(0, Math.floor(seconds));
	const [h, m, s] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60];
	return h ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`;
}

/** 2 h 05, or 12 min. */
export function length(milliseconds: number): string {
	const minutes = Math.round(milliseconds / 60_000);
	if (minutes >= 6000) return `${Math.round(minutes / 60).toLocaleString('fr-FR')} h`;
	return minutes >= 60 ? `${Math.floor(minutes / 60)} h ${two(minutes % 60)}` : `${minutes} min`;
}

/** Minutes in a day. */
export const DAY = 1440;

/** Minutes since midnight as 06:30. */
export const hour = (minutes: number) => `${two(Math.floor(minutes / 60))}:${two(minutes % 60)}`;

export function minutes(hour: string): number {
	const [h = 0, m = 0] = hour.split(':').map(Number);
	return h * 60 + m;
}

export function at(unix: number, timezone: string, options: Intl.DateTimeFormatOptions = {}): string {
	return new Intl.DateTimeFormat('fr-FR', {
		timeZone: timezone,
		hour: '2-digit',
		minute: '2-digit',
		...options
	}).format(unix * 1000);
}

/** 29 déc. 2026 */
export const date = (unix: number, timezone: string) =>
	new Intl.DateTimeFormat('fr-FR', {
		timeZone: timezone,
		day: 'numeric',
		month: 'short',
		year: 'numeric'
	}).format(unix * 1000);

/** Day, from 0 (Monday), and minute at the station, not in the browser. */
export function localTime(unix: number, timezone: string): { day: number; minute: number } {
	const parts = new Intl.DateTimeFormat('en-GB', {
		timeZone: timezone,
		weekday: 'short',
		hour: '2-digit',
		minute: '2-digit',
		hourCycle: 'h23'
	}).formatToParts(unix * 1000);
	const part = (type: string) => parts.find((part) => part.type === type)?.value ?? '';
	return {
		day: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'].indexOf(part('weekday')),
		minute: Number(part('hour')) * 60 + Number(part('minute'))
	};
}

export const count = (n: number, one: string, many = `${one}s`) =>
	`${n.toLocaleString('fr-FR')} ${n < 2 ? one : many}`;

export const named = (item: { title: string; artist: string | null }) =>
	item.artist ? `${item.artist} – ${item.title}` : item.title;

export const playable = (track: Track) => !track.missing && !track.error;

export const DAYS = ['Lundi', 'Mardi', 'Mercredi', 'Jeudi', 'Vendredi', 'Samedi', 'Dimanche'];

export const CATEGORIES: Record<Category, { name: string; one: string; folder: string }> = {
	music: { name: 'Musique', one: 'Musique', folder: 'music' },
	jingle: { name: 'Jingles et promos', one: 'Jingle', folder: 'jingles' },
	podcast: { name: 'Chroniques et podcasts', one: 'Chronique', folder: 'podcasts' },
	ad: { name: 'Publicités', one: 'Publicité', folder: 'ads' },
	filler: { name: 'Comblages', one: 'Comblage', folder: 'fillers' }
};
export const ALL_CATEGORIES = Object.keys(CATEGORIES) as Category[];
export const kind = (name: Category | 'live') => (name === 'live' ? 'En direct' : CATEGORIES[name].one);
