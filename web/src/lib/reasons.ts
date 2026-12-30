// SPDX-License-Identifier: AGPL-3.0-only
import type { Play, Reason } from './api';
import { count, length } from './format';

/** 40 min, 5 h, 3 jours: about how long. */
export function about(seconds: number): string {
	const minutes = Math.max(1, Math.round(seconds / 60));
	if (minutes < 60) return `${minutes} min`;
	const hours = Math.round(minutes / 60);
	return hours < 48 ? `${hours} h` : count(Math.round(hours / 24), 'jour');
}

function eased({ eased }: Reason): string[] {
	if (!eased) return [];
	const left = (of: string, seconds: number | null) => {
		if (seconds === null) return [];
		return [`écart ${of} ${seconds ? `raccourci à ${length(seconds * 1000)}` : 'levé'} faute de musique`];
	};
	return [...left('de l’artiste', eased.artist), ...left('du titre', eased.title)];
}

/** A name between quotation marks, which stay with it at the end of a line. */
const quote = (name: string) => `«\u00a0${name}\u00a0»`;

/** Why something went on air, in one sentence. Nothing: a live, or before the history kept it. */
export function why(play: Pick<Play, 'reason' | 'interruption' | 'started_at'>): string {
	const { reason, interruption, started_at } = play;
	if (interruption) return `Interruption ${quote(interruption)}`;
	if (!reason) return '';
	const { rule, clock, step, playlist, heard_at, room } = reason;
	if (rule === 'hand') return `Choisi à la main dans ${quote('À suivre')}`;
	if (rule === 'filler') return 'Comblage avant ce qui commence à l’heure pile';
	const where = playlist ? `dans ${quote(playlist)}` : 'dans toute la musique';
	const how = {
		shuffle: `Au hasard ${where}`,
		order: `À son tour ${where}`,
		latest: `Le plus récent ${where}`,
		interruption: ''
	}[rule];
	const details = [
		...(rule === 'shuffle'
			? [heard_at === null ? 'jamais passé' : `pas entendu depuis ${about(started_at - heard_at)}`]
			: []),
		...eased(reason),
		...(room === null ? [] : ['assez court pour finir avant l’heure pile'])
	];
	const from = !clock
		? ''
		: step === null
			? `Rien à diffuser dans la clock ${quote(clock)}. `
			: ` (clock ${quote(clock)}, étape ${step})`;
	const sentence = [how, ...details].join(', ');
	return step === null ? `${from}${sentence}` : `${sentence}${from}`;
}
