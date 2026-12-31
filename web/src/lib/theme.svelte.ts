// SPDX-License-Identifier: AGPL-3.0-only
import { MediaQuery } from 'svelte/reactivity';

export type Theme = 'light' | 'dark' | 'auto';

/** Read by `app.html` too, before the first drawing. */
const KEY = 'fadrcast-theme';
const system = new MediaQuery('(prefers-color-scheme: dark)');
const stored = localStorage.getItem(KEY);
let chosen = $state<Theme>(stored === 'light' || stored === 'dark' ? stored : 'auto');

/** The choice of this browser; « auto » follows the system. */
export const theme = {
	get chosen() {
		return chosen;
	},
	get dark() {
		return chosen === 'auto' ? system.current : chosen === 'dark';
	}
};

function paint(value: Theme) {
	// CSS first: what reads the colours is drawn again as soon as the choice changes.
	document.documentElement.dataset.theme = value;
	for (const meta of document.querySelectorAll<HTMLMetaElement>('meta[name="theme-color"]')) {
		const { scheme } = meta.dataset;
		meta.media =
			value === 'auto' ? `(prefers-color-scheme: ${scheme})` : value === scheme ? 'all' : 'not all';
	}
}
paint(chosen);

export function choose(value: Theme) {
	paint(value);
	chosen = value;
	localStorage.setItem(KEY, value);
}
