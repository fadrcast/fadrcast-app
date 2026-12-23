// SPDX-License-Identifier: AGPL-3.0-only
type Cell = string | number | null | undefined;

/** Save a table as a file that French spreadsheets open as it is. */
export function download(name: string, header: string[], rows: Cell[][]) {
	const cell = (value: Cell) => {
		if (value === null || value === undefined) return '';
		if (typeof value === 'number') return String(value).replace('.', ',');
		// A title that starts like a formula must stay a title.
		const text = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
		return /[";\n\r]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
	};
	const text = [header, ...rows].map((row) => row.map(cell).join(';')).join('\r\n');
	const url = URL.createObjectURL(new Blob(['﻿', text], { type: 'text/csv;charset=utf-8' }));
	const link = document.createElement('a');
	link.href = url;
	link.download = name;
	link.click();
	setTimeout(() => URL.revokeObjectURL(url), 1000);
}
