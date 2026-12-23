// SPDX-License-Identifier: AGPL-3.0-only
import type { Session, User } from './api';

/** Who is signed in. `undefined` until the server answers. */
export const session = $state<{ user: User | null | undefined; setup: boolean }>({
	user: undefined,
	setup: false
});

export function signedIn(answer: Session) {
	session.user = answer.user;
	session.setup = answer.setup;
}
