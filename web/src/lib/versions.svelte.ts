// SPDX-License-Identifier: AGPL-3.0-only
import type { AppUpdate, Outcome, Stage, UpdateReason, Versions } from './api';
import { call, get } from './client';

/** What administrators of the server know about the versions of Fadrcast. */
export const versions = $state<{ now: Versions | undefined }>({ now: undefined });

export const load = async () => (versions.now = await get<Versions>('/updates'));

export const ask = async (method: 'POST' | 'PATCH', path: string, body?: unknown) =>
	(versions.now = await call<Versions>(method, `/updates${path}`, body));

export const STAGES: Record<Stage, string> = {
	downloading: 'Téléchargement',
	saving: 'Sauvegarde de la base',
	restarting: 'Redémarrage',
	checking: 'Vérification de l’antenne',
	restoring: 'Retour à la version précédente'
};

export const OUTCOMES: Record<Outcome, string> = {
	done: 'Installée',
	failed: 'Échec, rien n’a changé',
	rolled_back: 'Échec, version précédente remise',
	broken: 'Échec, radio arrêtée'
};

export const REASONS: Record<UpdateReason, string> = {
	not_newer: 'Cette version était déjà installée.',
	no_room: 'Il ne reste pas assez de place sur le disque : il faut 3 Go.',
	download: 'La nouvelle version n’a pas pu être téléchargée.',
	backup: 'La base n’a pas pu être sauvegardée.',
	settings: 'Le réglage de la version n’a pas pu être modifié sur le serveur.',
	start: 'La nouvelle version ne démarre pas.',
	silent: 'La radio ne s’entendait plus avec la nouvelle version.',
	interrupted: 'La mise à jour a été interrompue.',
	no_updater: 'Le service de mise à jour n’a pas répondu.'
};

const WEEK = 7 * 86_400;

/** The last update, when it failed and nobody can ignore it. */
export function failure(now: Versions): AppUpdate | undefined {
	const [last] = now.history;
	const recent = !!last?.finished_at && Date.now() / 1000 - last.finished_at < WEEK;
	return recent && last.outcome !== 'done' ? last : undefined;
}

/** vendredi 2 janvier vers 4 h */
export function night(unix: number, timezone: string): string {
	const part = (options: Intl.DateTimeFormatOptions) =>
		new Intl.DateTimeFormat('fr-FR', { timeZone: timezone, ...options }).format(unix * 1000);
	const hour = part({ hour: 'numeric', hourCycle: 'h23' }).replace(/\D/g, '');
	const day = part({ weekday: 'long', day: 'numeric', month: 'long' }).replace(' 1 ', ' 1er ');
	return `${day} vers ${Number(hour)} h`;
}
