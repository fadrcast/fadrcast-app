// SPDX-License-Identifier: AGPL-3.0-only
import type { Point, Points, Track } from './api';
import { download } from './client';

export const POINTS: Record<Point, { name: string; short: string; hint: string }> = {
	start: { name: 'Début', short: 'Début', hint: 'La lecture commence ici.' },
	intro: { name: 'Fin d’intro', short: 'Intro', hint: 'Repère seulement, sans effet à l’antenne.' },
	next: { name: 'Départ du titre suivant', short: 'Suivant', hint: 'Il démarre ici, par-dessus la fin.' },
	end: { name: 'Fin', short: 'Fin', hint: 'La lecture s’arrête ici.' }
};
export const ALL_POINTS = Object.keys(POINTS) as Point[];
/** Two tracks do not play together longer than that. */
const LONGEST = 30_000;

/** Where a point may go without passing over the others. */
export function bounds(point: Point, points: Points, duration: number): [number, number] {
	const { start, next, end } = points;
	const from = start ?? 0;
	const to = end ?? duration;
	switch (point) {
		case 'start':
			return [0, Math.min(to, points.intro ?? to, next ?? to) - 1];
		case 'intro':
			return [from, to];
		case 'next':
			return [Math.max(from + 1, to - LONGEST), to];
		case 'end':
			return [
				Math.max(from + 1, points.intro ?? 0, next ?? 0),
				Math.min(duration, next === null ? duration : next + LONGEST)
			];
	}
}

export const clamp = (value: number, [low, high]: [number, number]) =>
	Math.round(Math.min(Math.max(value, low), high));

/** 1:04.250 */
export function precise(ms: number): string {
	const seconds = (ms % 60_000) / 1000;
	return `${Math.floor(ms / 60_000)}:${seconds.toFixed(3).padStart(6, '0')}`;
}

/** Milliseconds of `1:04.250`, `64,25` or `1:04`; `null` when it is something else. */
export function parse(text: string): number | null {
	const match = /^(?:(\d+):)?(\d+(?:[.,]\d+)?)$/.exec(text.trim());
	return match ? Math.round((Number(match[1] ?? 0) * 60 + Number(match[2]!.replace(',', '.'))) * 1000) : null;
}

/** How a track starts over the end of another: the same rules as the server, in milliseconds. */
export function mix(
	from: { track: Track; points: Points; byHand: boolean },
	to: Track,
	crossfade: number
): { overlap: number; fadeIn: boolean } {
	const played = (track: Track, { start, end }: Points) => (end ?? track.duration_ms) - (start ?? 0);
	const fade = (track: Track, points: Points) => Math.min(crossfade * 1000, played(track, points) / 3);
	const music = from.track.category === 'music' && to.category === 'music';
	const { next, end } = from.points;
	if (next !== null && (from.byHand || music))
		return {
			overlap: Math.min((end ?? from.track.duration_ms) - next, played(to, to.points)),
			fadeIn: false
		};
	if (!music) return { overlap: 0, fadeIn: false };
	return { overlap: Math.min(fade(from.track, from.points), fade(to, to.points)), fadeIn: true };
}

/** A part of a track, heard from `after` on. Times are in milliseconds. */
export interface Part {
	/** Address of the track in the API. */
	track: string;
	from: number;
	length: number;
	after?: number;
	fadeIn?: number;
	fadeOut?: number;
}

/** Plays parts of tracks exactly when asked, which an <audio> element cannot do. */
export class Sound {
	/** What is heard, as named by the caller. */
	playing = $state<string | null>(null);
	/** Milliseconds since the beginning. */
	elapsed = $state(0);
	#context?: AudioContext;
	#sources: AudioBufferSourceNode[] = [];
	#request = 0;

	async play(name: string, parts: Part[]) {
		this.stop();
		const mine = ++this.#request;
		this.playing = name;
		// Created on a click: browsers refuse it otherwise.
		const context = (this.#context ??= new AudioContext());
		try {
			await context.resume();
			const buffers = await Promise.all(
				parts.map(async ({ track, from, length }) =>
					context.decodeAudioData(
						await download(`${track}/excerpt?from=${Math.round(from)}&length=${Math.round(length)}`)
					)
				)
			);
			if (mine !== this.#request) return;
			const start = context.currentTime + 0.05;
			let last = 0;
			parts.forEach(({ after = 0, length, fadeIn = 0, fadeOut = 0 }, index) => {
				const source = new AudioBufferSourceNode(context, { buffer: buffers[index] });
				const volume = new GainNode(context);
				const at = start + after / 1000;
				if (fadeIn) {
					volume.gain.setValueAtTime(0, at);
					volume.gain.linearRampToValueAtTime(1, at + fadeIn / 1000);
				}
				if (fadeOut) {
					volume.gain.setValueAtTime(1, at + (length - fadeOut) / 1000);
					volume.gain.linearRampToValueAtTime(0, at + length / 1000);
				}
				source.connect(volume).connect(context.destination);
				source.start(at);
				this.#sources.push(source);
				last = Math.max(last, after + buffers[index]!.duration * 1000);
			});
			const follow = () => {
				if (mine !== this.#request) return;
				this.elapsed = Math.max(0, (context.currentTime - start) * 1000);
				if (this.elapsed >= last) this.stop();
				else requestAnimationFrame(follow);
			};
			follow();
		} catch (error) {
			if (mine === this.#request) this.stop();
			throw error;
		}
	}

	stop() {
		this.#request++;
		for (const source of this.#sources) source.stop();
		this.#sources = [];
		this.playing = null;
		this.elapsed = 0;
	}
}
