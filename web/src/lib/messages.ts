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
	'Only an administrator of the server can do this.': 'Seul un administrateur du serveur peut faire cela.',
	'Your role in this team does not allow this.': 'Ton rôle dans cette équipe ne le permet pas.',
	'Only an owner of the team can do this.': 'Seul un propriétaire de l’équipe peut faire cela.',
	'A team always has an owner: choose another one first.':
		'Une équipe a toujours un propriétaire : désignes-en un autre avant.',
	'You are already in this team.': 'Tu fais déjà partie de cette équipe.',
	'This invitation was used, removed or is too old. Ask for another one.':
		'Cette invitation a déjà servi, a été annulée ou n’est plus valable. Demandes-en une autre.',
	'Another station already has this address.': 'Une autre station a déjà cette adresse.',
	'Expected something like /stream/my-radio: lowercase letters, digits and dashes.':
		'Exemple attendu : /stream/ma-radio, en minuscules, chiffres et tirets.',
	'Take the station off air to change its address.': 'Mets la station hors antenne pour changer son adresse.',
	'This server does not accept new accounts.': 'Ce serveur n’accepte pas de nouveau compte.',
	'This server does not send e-mails.': 'Ce serveur n’envoie pas d’e-mails.',
	'This link was used or is too old. Ask for another one.':
		'Ce lien a déjà servi ou n’est plus valable. Demandes-en un autre.',
	'The e-mail did not leave. Check the address, or send the link yourself.':
		'Le message n’est pas parti. Vérifie l’adresse, ou laisse-la vide et envoie le lien toi-même.',
	'Nobody else manages this server: choose another administrator first.':
		'Personne d’autre n’administre ce serveur : désigne un autre administrateur avant.',
	'there is no music to play yet': 'Il n’y a pas encore de musique à diffuser.',
	'The server is not allowed to delete some of these files.':
		'Le serveur n’a pas le droit de supprimer certains de ces fichiers.',
	'One of the periods ends before it starts, or has a day that does not exist.':
		'Une des périodes se termine avant de commencer.',
	'Only ads and podcasts have periods.':
		'Seules les publicités et les chroniques ont des périodes de diffusion.',
	'A podcast has one period, with a first and a last day.':
		'Une chronique a un premier et un dernier jour, sans autre réglage.',
	'The last day comes before the first one.': 'Le dernier jour est avant le premier.',
	'Expected an address that starts with https://.': 'Il faut une adresse qui commence par https://.',
	'This address leads inside the network of the server.':
		'Cette adresse mène à l’intérieur du réseau du serveur : elle est refusée.',
	'This address does not give the feed of a podcast.': 'Cette adresse ne donne pas le flux RSS d’un podcast.',
	'This feed has no episode to listen to.': 'Ce flux ne contient aucun épisode à écouter.',
	'Another simulation is under way: try again in a moment.':
		'Une autre simulation est en cours : réessaie dans un instant.',
	'This station already follows this podcast.': 'Cette station suit déjà ce podcast.',
	'This station follows all the podcasts it can: delete one first.':
		'Cette station suit déjà le maximum de podcasts : supprimes-en un avant.',
	'This station follows all the addresses it can: delete one first.':
		'Cette station suit déjà le maximum d’adresses : supprimes-en une avant.',
	'There is no audio file at this address.': 'Il n’y a pas de fichier audio à cette adresse.',
	'This file is too large.': 'Ce fichier est trop lourd : 500 Mo au plus.',
	'There is not enough room left on the server.': 'Il ne reste pas assez de place sur le serveur.',
	'The server cannot write in its music folder.':
		'Le serveur ne peut pas écrire dans son dossier de musique.',
	'This site does not answer.': 'Ce site ne répond pas.',
	'This site stopped answering.': 'Ce site a cessé de répondre.',
	'This site cannot be reached.': 'Ce site est injoignable.',
	'This address leads from one page to another without end.':
		'Cette adresse renvoie sans fin d’une page à l’autre.',
	'Choose a file, a playlist or the ads of the moment.': 'Choisis un fichier.',
	'Say how long the ads may last.': 'Indique une durée maximale.',
	'A repetition needs both an interval and a last time.': 'Indique l’intervalle et la dernière heure.',
	'Expected codes of two capital letters, such as FR.': 'Code de pays inconnu.',
	'This server has no country database: set GEOIP_DATABASE first.': 'Ce serveur n’a pas de base de pays.',
	'Choose at least one country.': 'Choisis au moins un pays.',
	'Add the message that refused listeners will hear first.':
		'Ajoute d’abord le message que les auditeurs bloqués entendront.',
	'Expected an MP3 file.': 'Il faut un fichier MP3.',
	'This sound is longer than 5 minutes.': 'Ce son dure plus de 5 minutes.',
	'This file is not a sound Fadrcast can read.': 'Ce fichier n’est pas un son lisible.',
	'Let every country in before removing the message.':
		'Ouvre la radio à tous les pays avant de retirer le message.',
	'An update is already under way.': 'Une mise à jour est déjà en cours.',
	'The update service does not run.': 'Le service de mise à jour ne tourne pas sur ce serveur.',
	'This version does not exist, or is not newer.':
		'Cette version n’existe plus, ou est déjà installée. Recharge la page.',
	'Read what this version asks for first.': 'Lis d’abord ce que cette version demande.',
	'This track is not to come any more.': 'Ce titre n’est plus dans la liste : elle vient de changer.',
	'Choose some music, a jingle or a podcast.': 'Choisis une musique, un jingle ou une chronique.',
	'This file cannot be played.': 'Ce fichier est absent ou illisible.',
	'The same track is there twice.': 'Le même fichier est présent deux fois.',
	'One of the tracks does not exist or is of another category.':
		'Un des fichiers n’existe plus ou a changé de catégorie. Recharge la page.'
};

const patterns: [RegExp, (...parts: string[]) => string][] = [
	[/^This site answers with the error (\d+)\.$/, (n) => `Ce site répond par l’erreur ${n}.`],
	[/^The .+ field is required\.$/, () => 'Ce champ est obligatoire.'],
	[/^The .+ has already been taken\.$/, () => 'Déjà utilisé : choisis autre chose.'],
	[/valid email/, () => 'Cette adresse e-mail n’est pas valable.'],
	[/must be at least (\d+) characters/, (n) => `Au moins ${n} caractères.`],
	[/must not be (?:greater|longer) than (\d+) characters/, (n) => `Au plus ${n} caractères.`],
	[/must be between ([\d.]+) and (\d+(?:\.\d+)?)/, (a, b) => `Entre ${a} et ${b}.`],
	[/only contain letters, numbers, dashes/, () => 'Lettres, chiffres, tirets et tirets bas seulement.'],
	[/^The selected .+ is invalid\.$/, () => 'Ce choix n’existe plus.'],
	[/^It overlaps a slot of the clock (.+)\.$/, (name) => `Ce créneau en chevauche un autre : « ${name} ».`],
	[
		/^The points must follow each other/,
		() => 'Les points doivent se suivre, et le titre suivant partir 30 s au plus avant la fin.'
	],
	[
		/^(.+): not an audio file$/,
		(name) => `« ${name} » n’est pas un fichier audio. Les autres fichiers de l’envoi sont gardés.`
	],
	[
		/^Nobody else owns the team (.+): give it another owner first\.$/,
		(name) => `L’équipe « ${name} » n’a pas d’autre propriétaire : il faut en désigner un avant.`
	],
	[
		/^(\d+) stations are already on air/,
		(n) => `Ce serveur ne peut pas diffuser plus de ${n} stations à la fois.`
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
