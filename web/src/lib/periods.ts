// SPDX-License-Identifier: AGPL-3.0-only
import type { Period } from './api';
import { show, type Day } from './dates';
import { DAYS, hour } from './format';

export type AdState = 'current' | 'upcoming' | 'over';

/** From the dates only: an ad limited to the morning is current all day long. */
export function adState(periods: Period[], today: Day): AdState {
	const includes = ({ starts_on, ends_on }: Period) =>
		(starts_on ?? '') <= today && (ends_on ?? '9999') >= today;
	if (!periods.length || periods.some(includes)) return 'current';
	return periods.some(({ starts_on }) => starts_on && starts_on > today) ? 'upcoming' : 'over';
}

const short = (day: number) => DAYS[day]!.slice(0, 3).toLowerCase();

/** « lun.–ven. », or each day when they do not follow one another. */
export function daysOf(days: number[]): string {
	const sorted = [...days].sort();
	if (!sorted.length || sorted.length === 7) return '';
	const [first, last] = [sorted[0]!, sorted.at(-1)!];
	if (sorted.length > 2 && last - first === sorted.length - 1) return `${short(first)}–${short(last)}`;
	return sorted.map(short).join(', ');
}

export function describe({ starts_on, ends_on, days, hours }: Period, today: Day): string {
	const day = (date: Day) =>
		show(date, {
			day: 'numeric',
			month: 'short',
			...(date.slice(0, 4) !== today.slice(0, 4) && { year: 'numeric' })
		});
	const dates =
		starts_on && starts_on === ends_on
			? `le ${day(starts_on)}`
			: [starts_on && `du ${day(starts_on)}`, ends_on && `au ${day(ends_on)}`]
					.filter(Boolean)
					.join(' ')
					.replace(/^au /, 'jusqu’au ');
	const open = starts_on && !ends_on ? dates.replace(/^du /, 'à partir du ') : dates;
	const times = hours
		.map(({ starts_at, ends_at }) => `${hour(starts_at)}–${hour(ends_at % 1440)}`)
		.join(', ');
	return [open, daysOf(days), times].filter(Boolean).join(' · ') || 'toujours';
}
