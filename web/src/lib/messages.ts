// SPDX-License-Identifier: AGPL-3.0-only
/** What the API says in English, for people who read French. */
const exact: Record<string, string> = {
	'These credentials do not match our records.': 'Adresse ou mot de passe incorrect.',
	'The first administrator already exists.': 'Le premier administrateur existe déjà.',
	'This is not the code shown in the log of the server.':
		'Ce n’est pas le code affiché dans le journal du serveur.',
	'This time zone does not exist. Expected a name such as Europe/Paris.':
		'Ce fuseau horaire n’existe pas. Exemple attendu : Europe/Paris.',
	'The password is incorrect.': 'Ce n’est pas le mot de passe actuel.',
	'another operation is in progress': 'Une autre opération est en cours. Réessaie dans un instant.',
	'You cannot remove your own administrator role.':
		'Tu ne peux pas retirer ton propre rôle d’administrateur.',
	'You cannot delete your own account.': 'Tu ne peux pas supprimer ton propre compte.',
	'Only an administrator can do this.': 'Seul un administrateur peut faire cela.',
	'The file is still in the music folder: remove it there first.':
		'Le fichier est encore dans le dossier de musique : retire-le d’abord de là.',
	'The same track is there twice.': 'Le même morceau est présent deux fois.',
	'One of the tracks does not exist.': 'Un des morceaux n’existe plus. Recharge la page.'
};

const patterns: [RegExp, (...parts: string[]) => string][] = [
	[/^The .+ field is required\.$/, () => 'Ce champ est obligatoire.'],
	[/^The .+ has already been taken\.$/, () => 'Déjà utilisé : choisis autre chose.'],
	[/valid email/, () => 'Cette adresse e-mail n’est pas valable.'],
	[/must be at least (\d+) characters/, (n) => `Au moins ${n} caractères.`],
	[/must not be (?:greater|longer) than (\d+) characters/, (n) => `Au plus ${n} caractères.`],
	[/must be between ([\d.]+) and ([\d.]+)/, (a, b) => `Entre ${a} et ${b}.`],
	[/only contain letters, numbers, dashes/, () => 'Lettres, chiffres, tirets et tirets bas seulement.'],
	[/^The selected .+ is invalid\.$/, () => 'Ce choix n’existe plus.'],
	[
		/^It overlaps a slot of the playlist (.+)\.$/,
		(name) => `Ce créneau en chevauche un autre : « ${name} ».`
	],
	[
		/^(.+): not an audio file$/,
		(name) => `« ${name} » n’est pas un fichier audio. Les autres fichiers de l’envoi sont gardés.`
	],
	[/Too many .*?(\d+) seconds?/i, (n) => `Trop d’essais. Réessaie dans ${n} secondes.`],
	[/not reach|not answer/i, () => 'Icecast ne répond pas.']
];

export function french(message: string): string {
	if (exact[message]) return exact[message];
	for (const [pattern, translate] of patterns) {
		const found = message.match(pattern);
		if (found) return translate(...found.slice(1));
	}
	return message;
}
