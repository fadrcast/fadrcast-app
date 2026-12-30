// SPDX-License-Identifier: AGPL-3.0-only
import type { ClockDetails, Slot, StationDetails, Step, Variety } from './api';
import { DAYS, clock, count as many, hour } from './format';

/** As many as in `app.css`. */
export const COLOURS = 8;
export const colour = (color: number) => `var(--clock-${color})`;

/** 2 × Musique Top */
export const stepName = ({ count, playlist }: Pick<Step, 'count' | 'playlist'>) => `${count} × ${playlist}`;

export const roundOf = ({ steps, duration_ms }: ClockDetails) =>
	!steps.length
		? 'Aucune étape : la musique de la bibliothèque passe à sa place.'
		: duration_ms
			? `Un tour dure ${clock(duration_ms / 1000)} en moyenne.`
			: 'Rien à diffuser : la musique de la bibliothèque passe à sa place.';

/** lun., mar., 06:00 – 09:00 */
export function slotTime({ days, starts_at, ends_at }: Slot): string {
	const when =
		days.length === 7 ? 'tous les jours' : days.map((day) => DAYS[day]!.slice(0, 3).toLowerCase()).join(', ');
	return `${when}, ${hour(starts_at)} – ${hour(ends_at % 1440)}`;
}

type Gaps = Pick<StationDetails, 'artist_gap' | 'title_gap'>;
type Turns = Pick<Step, 'playlist_id' | 'count' | 'mode'>;

/**
 * The playlists of a clock where titles or artists come back sooner than the station asks, on average. `round`: how
 * long the clock takes, in milliseconds. Without steps, all the music of the library.
 */
export function shortages(
	{ artist_gap, title_gap }: Gaps,
	varieties: Variety[],
	steps: Turns[] = [],
	round = 0,
	name = (_id: number): string => ''
): string[] {
	const found: string[] = [];
	for (const { playlist_id, titles, artists, average_ms } of varieties) {
		if ((playlist_id === null) !== !steps.length) continue;
		// The gaps are for what plays at random.
		const drawn = steps.filter((step) => step.playlist_id === playlist_id && step.mode === 'shuffle');
		const turns = playlist_id === null ? 1 : drawn.reduce((sum, step) => sum + (step.count || 0), 0);
		const lasts = playlist_id === null ? average_ms : round;
		if (!turns || !lasts) continue;
		const needed = (gap: number | null) => Math.ceil(((gap || 0) * 60_000 * turns) / lasts);
		const who = playlist_id === null ? 'Toute la musique' : `« ${name(playlist_id)} »`;
		const line = (there: number, one: string, needs: number) =>
			`${who} : ${many(there, one)}, il en faudrait environ ${needs.toLocaleString('fr-FR')}.`;
		if (titles < needed(title_gap)) found.push(line(titles, 'titre', needed(title_gap)));
		if (artists < needed(artist_gap)) found.push(line(artists, 'artiste', needed(artist_gap)));
	}
	return found;
}
