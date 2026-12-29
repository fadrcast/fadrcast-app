// SPDX-License-Identifier: AGPL-3.0-only
import type { Interruption, InterruptionDetails, MissReason, AdBreak, Outlook } from './api';
import { DAY, DAYS, at, clock, hour, localTime } from './format';

export const MISSED: Record<MissReason, string> = {
	live: 'un direct était en cours',
	empty: 'aucun fichier à diffuser'
};

const lower = (day: number) => DAYS[day]!.toLowerCase();

/** Tous les jours, Du lundi au vendredi, Le week-end, Mardi et jeudi */
function daysOf(chosen: number[]): string {
	const days = [...chosen].sort();
	const [first = 0, last = 0] = [days[0], days.at(-1)];
	if (days.length === 7) return 'Tous les jours';
	if (days.length === 1) return `Le ${lower(first)}`;
	if (days.length === 2 && first === 5) return 'Le week-end';
	if (days.length > 2 && last - first === days.length - 1) return `Du ${lower(first)} au ${lower(last)}`;
	const names = days.map((day, index) => (index ? lower(day) : DAYS[day]!));
	return `${names.slice(0, -1).join(', ')} et ${names.at(-1)}`;
}

/** Every time it plays from one of its days, in minutes: past 24 hours, it is on the next day. */
export function times({ starts_at, every, until }: Interruption): number[] {
	if (!every || until === null) return [starts_at];
	const length = (until + DAY - starts_at) % DAY;
	return Array.from({ length: Math.floor(length / every) + 1 }, (_, index) => starts_at + index * every);
}

/** Tous les jours, toutes les heures de 06:10 à 23:10 */
export function when(interruption: Interruption): string {
	const { days, every } = interruption;
	const all = times(interruption);
	const [first, last] = [all[0]!, all.at(-1)!];
	if (!every || first === last) return `${daysOf(days)} à ${hour(first)}`;
	const pace =
		every === 60 ? 'toutes les heures' : `toutes les ${every % 60 ? `${every} min` : `${every / 60} h`}`;
	return `${daysOf(days)}, ${pace} de ${hour(first)} à ${hour(last % DAY)}${last >= DAY ? ' le lendemain' : ''}`;
}

/** aujourd’hui 14:10, demain 07:30, samedi 10:00 */
export function next(unix: number, now: number, timezone: string): string {
	const ahead = (localTime(unix, timezone).day - localTime(now, timezone).day + 7) % 7;
	// The same day of the next week is not today.
	const near = unix - now < 2 * 86_400 ? ['aujourd’hui', 'demain'][ahead] : undefined;
	return near ? `${near} ${at(unix, timezone)}` : at(unix, timezone, { weekday: 'long' });
}

/** intro → 3 × Publicités (dans l’ordre) → extro, sur fond de « Tapis » */
export function what(interruption: InterruptionDetails): string {
	const { intro, outro, bed, source, playlist_id, count, mode, ads, max_seconds } = interruption;
	const order = { shuffle: '', sequential: ', dans l’ordre', latest: ', le plus récent' }[mode];
	const main = ads
		? `Publicités du moment (${clock(max_seconds ?? 0)} au plus)`
		: source === null
			? 'fichier supprimé'
			: playlist_id
				? `${count} × ${source}${order}`
				: source;
	return [intro, main, outro].filter(Boolean).join(' → ') + (bed ? `, sur fond de « ${bed} »` : '');
}

/** Pub A, Pub B (1:05) */
export const pageOf = ({ ads, duration_ms }: AdBreak) => `${ads.join(', ')} (${clock(duration_ms / 1000)})`;

/** Nothing when there is always something to play. */
export function warning({ times, empty }: Outlook, ads: boolean): string | null {
	if (!empty) return null;
	const reason = ads
		? 'aucune publicité assez courte n’est dans sa période'
		: 'fichiers absents, ou publicités hors de leur période';
	return empty === times
		? `Rien à diffuser dans les 7 prochains jours : ${reason}.`
		: `Rien à diffuser pour ${empty} passage${empty > 1 ? 's' : ''} sur ${times} dans les 7 prochains jours : ${reason}.`;
}
