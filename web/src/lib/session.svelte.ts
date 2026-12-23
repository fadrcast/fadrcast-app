// SPDX-License-Identifier: AGPL-3.0-only
import type { Membership, Role, Session, User } from './api';
import { call } from './client';
import { attempt } from './toast.svelte';

/** Who is signed in, and in which teams. `undefined` until the server answers. */
export const session = $state<{ user: User | null | undefined; setup: boolean; teams: Membership[] }>({
	user: undefined,
	setup: false,
	teams: []
});

export function signedIn(answer: Session) {
	session.user = answer.user;
	session.setup = answer.setup;
	session.teams = answer.teams;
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
