// SPDX-License-Identifier: AGPL-3.0-only
import type { Interruption, InterruptionDetails, MissReason, AdBreak, Outlook } from './api';
import { DAYS, clock, hour } from './format';

const DAY = 1440;

export const MISSED: Record<MissReason, string> = {
	live: 'un direct était en cours',
	empty: 'aucun fichier à diffuser'
};

/** lun., mar., à 08:00, puis toutes les 20 min jusqu’à 10:00 */
export function when({ days, starts_at, every, until }: Interruption): string {
	const names =
		days.length === 7 ? 'tous les jours' : days.map((day) => DAYS[day]!.slice(0, 3).toLowerCase()).join(', ');
	const repeat = every && until !== null ? `, puis toutes les ${every} min jusqu’à ${hour(until)}` : '';
	return `${names} à ${hour(starts_at)}${repeat}`;
}

/** intro → 3 × Publicités (dans l’ordre) → extro */
export function what(interruption: InterruptionDetails): string {
	const { intro, outro, source, playlist_id, count, mode, ads, max_seconds } = interruption;
	const order = mode === 'sequential' ? ', dans l’ordre' : '';
	const main = ads
		? `Publicités du moment (${clock(max_seconds ?? 0)} au plus)`
		: source === null
			? 'fichier supprimé'
			: playlist_id
				? `${count} × ${source}${order}`
				: source;
	return [intro, main, outro].filter(Boolean).join(' → ');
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

/** What a day of the week shows, in minutes: a point when it happens once, a span when it repeats. */
export type Mark = { from: number; to: number; items: InterruptionDetails[] };

/** Closer than this, two marks would hide each other. */
const CLOSE = 35;

export function marks(all: InterruptionDetails[]): Mark[][] {
	const week: Mark[][] = DAYS.map(() => []);
	const active = all.filter((item) => item.active).sort((a, b) => a.starts_at - b.starts_at);
	for (const item of active) {
		const { starts_at, every, until } = item;
		for (const day of item.days) {
			if (every && until !== null) {
				const end = until < starts_at ? until + DAY : until;
				week[day]!.push({ from: starts_at, to: Math.min(end, DAY), items: [item] });
				if (end > DAY) week[(day + 1) % 7]!.push({ from: 0, to: end - DAY, items: [item] });
				continue;
			}
			const near = week[day]!.find(({ from, to }) => from === to && starts_at - from < CLOSE);
			if (near) near.items.push(item);
			else week[day]!.push({ from: starts_at, to: starts_at, items: [item] });
		}
	}
	return week;
}
