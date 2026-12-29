// SPDX-License-Identifier: AGPL-3.0-only
import { french } from './messages';
import { session } from './session.svelte';

/** An answer of the API that is not a success. */
export class ApiError extends Error {
	constructor(
		public status: number,
		message: string,
		/** Messages of each field of the form. */
		public fields: Record<string, string> = {}
	) {
		super(message);
	}
}

type Method = 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';

/** Over plain HTTP, browsers do not say where a request comes from: this token proves it. */
function token(): Record<string, string> {
	const cookie = document.cookie.split('; ').find((cookie) => cookie.startsWith('XSRF-TOKEN='));
	return cookie ? { 'X-XSRF-TOKEN': decodeURIComponent(cookie.slice('XSRF-TOKEN='.length)) } : {};
}

async function send(method: Method, path: string, body?: unknown): Promise<Response> {
	const headers: Record<string, string> = { Accept: 'application/json', ...token() };
	const files = body instanceof FormData;
	if (body !== undefined && !files) headers['Content-Type'] = 'application/json';
	let response: Response;
	try {
		response = await fetch(`/api${path}`, {
			method,
			headers,
			body: body === undefined ? undefined : files ? body : JSON.stringify(body)
		});
	} catch {
		throw new ApiError(0, 'Le serveur ne répond pas.');
	}
	if (response.ok) return response;
	if (response.status === 401) session.user = null;
	const answer = await response.json().catch(() => ({}));
	const fields = Object.entries<string[] | string>(answer.errors ?? {}).map(
		([name, messages]) => [name, french([messages].flat()[0] ?? '')] as const
	);
	const general: Record<number, string> = {
		404: 'Introuvable : la page est peut-être périmée.',
		413: 'Envoi trop lourd : 500 Mo au plus.',
		500: 'Erreur du serveur : le détail est dans son journal.'
	};
	const said = answer.message ?? 'Erreur inconnue.';
	const translated = french(said);
	const message =
		fields[0]?.[1] ?? (translated === said ? general[response.status] : undefined) ?? translated;
	throw new ApiError(response.status, message, Object.fromEntries(fields));
}

export async function call<T = void>(method: Method, path: string, body?: unknown): Promise<T> {
	const response = await send(method, path, body);
	return (response.status === 204 ? undefined : await response.json()) as T;
}

/** Something else than JSON. */
export const download = async (path: string) => (await send('GET', path)).arrayBuffer();

export const get = <T>(path: string) => call<T>('GET', path);

/** A page of a long list. */
export type Page<T> = {
	data: T[];
	current_page: number;
	last_page: number;
	total: number;
	from: number | null;
};
