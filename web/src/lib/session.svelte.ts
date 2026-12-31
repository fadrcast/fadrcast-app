// SPDX-License-Identifier: AGPL-3.0-only
import type { Role, Session, User } from './api';
import { call } from './client';
import { attempt } from './toast.svelte';

/** Who is signed in, and in which teams. `undefined` until the server answers. */
export const session = $state<Omit<Session, 'user'> & { user: User | null | undefined }>({
	user: undefined,
	setup: false,
	teams: [],
	registration: 'closed',
	mail: false,
	version: ''
});

export function signedIn(answer: Session) {
	Object.assign(session, answer);
}

export const logout = () =>
	attempt(async () => {
		await call('DELETE', '/session');
		session.user = null;
		session.teams = [];
	});

export const ROLES: Record<Role, string> = {
	owner: 'Propriétaire',
	admin: 'Administrateur',
	editor: 'Programmateur'
};

export const ROLE_HINTS: Record<Role, string> = {
	owner: 'Peut tout faire, jusqu’à supprimer l’équipe.',
	admin: 'Gère les réglages, les membres et la mise à l’antenne.',
	editor: 'Gère la bibliothèque, les playlists et le planning.'
};
