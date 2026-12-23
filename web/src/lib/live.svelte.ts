// SPDX-License-Identifier: AGPL-3.0-only
import type { Now } from './api';
import { get } from './client';

/** The server speaks at least every 20 seconds. */
const SILENCE = 50_000;

/** What is happening right now, told by the server as it changes. */
class Live {
	now = $state<Now | null>(null);
	/** The connection is lost: what is shown may be out of date. */
	stale = $state(false);
	/** Unix time of the server, in seconds, every second. */
	time = $state(Date.now() / 1000);
	#offset = 0;
	#heard = 0;
	#source: EventSource | undefined;
	#timer: ReturnType<typeof setInterval> | undefined;
	#retry = 0;

	#station = 0;

	start(station: number) {
		this.stop();
		this.now = null;
		this.stale = false;
		this.#station = station;
		this.#connect();
		this.#timer = setInterval(() => {
			this.time = Date.now() / 1000 + this.#offset;
			if (Date.now() - this.#heard > SILENCE) this.#lost();
		}, 500);
	}

	stop() {
		this.#source?.close();
		clearInterval(this.#timer);
		clearTimeout(this.#retry);
	}

	#connect() {
		this.#heard = Date.now();
		this.#source?.close();
		this.#source = new EventSource(`/api/stations/${this.#station}/events`);
		this.#source.addEventListener('update', (event) => {
			if (event.data === '</stream>') return this.#lost();
			this.now = JSON.parse(event.data);
			this.#heard = Date.now();
			this.#offset = this.now!.time - Date.now() / 1000;
			this.stale = false;
		});
		this.#source.addEventListener('error', () => this.#lost());
	}

	#lost() {
		this.stale = true;
		this.#source?.close();
		this.#heard = Date.now();
		clearTimeout(this.#retry);
		// An expired session never comes back by itself: ask, so that the sign-in form shows up.
		this.#retry = window.setTimeout(() => {
			get(`/stations/${this.#station}/engine`)
				.then(() => this.#connect())
				.catch(() => this.#lost());
		}, 3000);
	}
}

export const live = new Live();
