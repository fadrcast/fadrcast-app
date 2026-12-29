// SPDX-License-Identifier: AGPL-3.0-only
/** Minutes between two looks at an address. */
export const RHYTHMS: { every: number | null; name: string }[] = [
	{ every: null, name: 'Jamais : le fichier ne change pas' },
	{ every: 5, name: 'Toutes les 5 minutes' },
	{ every: 15, name: 'Tous les quarts d’heure' },
	{ every: 30, name: 'Toutes les demi-heures' },
	{ every: 60, name: 'Toutes les heures' },
	{ every: 180, name: 'Toutes les 3 heures' },
	{ every: 360, name: 'Toutes les 6 heures' },
	{ every: 1440, name: 'Tous les jours' }
];

export const rhythm = (every: number | null) =>
	RHYTHMS.find((one) => one.every === every)?.name ?? `Toutes les ${every} minutes`;
