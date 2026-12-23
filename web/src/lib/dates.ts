// SPDX-License-Identifier: AGPL-3.0-only
/** Days as text, `2026-12-23`: what the API speaks, whatever the time zone of the browser. */
export type Day = string;

const utc = (day: Day) => new Date(`${day}T12:00:00Z`);

export const today = (timezone: string): Day =>
	new Intl.DateTimeFormat('en-CA', { timeZone: timezone }).format(new Date());

export function shift(day: Day, days: number): Day {
	const date = utc(day);
	date.setUTCDate(date.getUTCDate() + days);
	return date.toISOString().slice(0, 10);
}

export const monday = (day: Day): Day => shift(day, -((utc(day).getUTCDay() + 6) % 7));

/** First day of a month, this many months later. */
export function month(day: Day, months: number): Day {
	const date = utc(`${day.slice(0, 8)}01`);
	date.setUTCMonth(date.getUTCMonth() + months);
	return date.toISOString().slice(0, 10);
}

export const show = (day: Day, options: Intl.DateTimeFormatOptions) =>
	new Intl.DateTimeFormat('fr-FR', { timeZone: 'UTC', ...options })
		.format(utc(day))
		.replace(/(^|\D)1 (?=\p{L})/u, '$11er ');
