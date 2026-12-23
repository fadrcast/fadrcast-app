// SPDX-License-Identifier: AGPL-3.0-only
type Toast = { id: number; text: string; bad: boolean };

export const toasts = $state<Toast[]>([]);
let last = 0;

export function toast(text: string, bad = false) {
	const id = ++last;
	toasts.push({ id, text, bad });
	setTimeout(() => dismiss(id), bad ? 8000 : 4000);
}

export function dismiss(id: number) {
	const index = toasts.findIndex((toast) => toast.id === id);
	if (index >= 0) toasts.splice(index, 1);
}

/** Do something, and say why when it fails. Returns whether it worked. */
export async function attempt(action: () => Promise<unknown>, done?: string): Promise<boolean> {
	try {
		await action();
		if (done) toast(done);
		return true;
	} catch (error) {
		toast(error instanceof Error ? error.message : String(error), true);
		return false;
	}
}
