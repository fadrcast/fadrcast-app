// SPDX-License-Identifier: AGPL-3.0-only
import type { Track } from './api';
import { live } from './live.svelte';
import { own } from './station.svelte';
import { toast } from './toast.svelte';

/** What is heard in the browser: the station, or a file of its library. One or the other, never both. */
class Listening {
	/** Nothing: the station. */
	track = $state<Track | null>(null);
	playing = $state(false);
	/** Seconds since the beginning of the file. */
	elapsed = $state(0);
	#audio = new Audio();
	#volume = $state(0.8);

	constructor() {
		const audio = this.#audio;
		audio.volume = this.#volume;
		audio.addEventListener('timeupdate', () => {
			if (this.track) this.elapsed = audio.currentTime;
		});
		// Also when the browser or a key of the keyboard does it. The station has no pause: it would resume late.
		audio.addEventListener('pause', () => {
			this.playing = false;
			if (!this.track) this.stop();
		});
		audio.addEventListener('play', () => (this.playing = true));
	}

	get volume() {
		return this.#volume;
	}
	set volume(volume: number) {
		this.#volume = this.#audio.volume = volume;
	}

	async #play(source: string, refusal: string) {
		this.#audio.src = source;
		try {
			await this.#audio.play();
		} catch (error) {
			// Something else was asked meanwhile.
			if (error instanceof DOMException && error.name === 'AbortError') return;
			this.stop();
			toast(refusal, true);
		}
	}

	/** Back to the station, silent. A stream left open would count as someone listening. */
	stop() {
		this.track = null;
		this.playing = false;
		this.elapsed = 0;
		if (!this.#audio.hasAttribute('src')) return;
		this.#audio.removeAttribute('src');
		this.#audio.load();
	}

	station() {
		this.stop();
		if (live.now?.engine.state !== 'running') return;
		return this.#play(`${live.now.stream_url}?t=${Date.now()}`, 'Impossible de lire le flux.');
	}

	/** Play a file from its beginning; again, pause it or go on. */
	file(track: Track) {
		if (this.track?.id === track.id) return this.toggle();
		this.stop();
		this.track = track;
		return this.#play(
			`/api${own(`/tracks/${track.id}/file`)}`,
			'Impossible de lire ce fichier : il est absent, ou ce navigateur ne connaît pas son format.'
		);
	}

	toggle() {
		if (!this.track) return this.playing ? this.stop() : this.station();
		if (this.playing) return this.#audio.pause();
		return this.#audio.play().catch(() => this.stop());
	}

	seek(seconds: number) {
		this.#audio.currentTime = this.elapsed = seconds;
	}
}

export const listening = new Listening();
