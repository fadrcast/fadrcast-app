// SPDX-License-Identifier: AGPL-3.0-only
import type { ClockDetails, Slot, Step } from './api';
import { DAYS, clock, hour } from './format';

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
