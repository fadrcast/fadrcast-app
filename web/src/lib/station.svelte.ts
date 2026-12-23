// SPDX-License-Identifier: AGPL-3.0-only
import { page } from '$app/state';
import type { Session } from './api';
import { get } from './client';
import { session, signedIn } from './session.svelte';

const KEY = 'fadrcast-station';
let last = $state(Number(localStorage.getItem(KEY)));

export const stations = () =>
	session.teams.flatMap((team) => team.stations.map((station) => ({ ...station, role: team.role })));

/** The station of the address; elsewhere, the last one that was open. */
export const current = {
	get station() {
		const all = stations();
		const asked = page.params.station;
		if (asked) return all.find((station) => station.id === Number(asked)) ?? null;
		return all.find((station) => station.id === last) ?? all[0] ?? null;
	},
	/** Whether the person may change settings and go on air. */
	get managed() {
		return !!this.station && this.station.role !== 'editor';
	}
};

export function remember(id: number) {
	last = id;
	localStorage.setItem(KEY, String(id));
}

/** Where something of the current station is: the same in the interface and in the API. */
export const own = (path: string) => `/stations/${current.station?.id ?? 0}${path}`;

/** Teams or stations changed. */
export const reload = async () => signedIn(await get<Session>('/session'));
