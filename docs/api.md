# API

Pour un site ou une application qui affiche les titres et le planning, voir l'[API publique](api-publique.md).

Celle-ci est l'API de l'interface web. Elle répond en JSON, sous `/api`. Avant la version 1.0, elle peut changer d'une version à l'autre. Les types exacts sont dans [`web/src/lib/api.ts`](../web/src/lib/api.ts), créés à partir du code du serveur.

## Se connecter

L'API utilise la même session que l'interface : un cookie, obtenu avec l'adresse et le mot de passe d'un compte. Il n'y a pas de jeton pour les scripts ; les clés des [assistants IA](mcp.md) ne servent qu'à eux.

Les requêtes qui modifient quelque chose doivent aussi renvoyer, dans l'en-tête `X-XSRF-TOKEN`, la valeur décodée du cookie `XSRF-TOKEN`.

Exemple avec `curl` et un mot de passe dans la variable `PASSWORD` :

```sh
url=https://radio.example.com/api
xsrf() { awk '$6 == "XSRF-TOKEN" { print $7 }' cookies.txt | sed 's/%3D/=/g; s/%2F/\//g; s/%2B/+/g'; }

curl -sc cookies.txt -o /dev/null $url/session
curl -sb cookies.txt -c cookies.txt -H "X-XSRF-TOKEN: $(xsrf)" -H "Origin: ${url%/api}" \
  --json "{\"email\": \"vous@example.com\", \"password\": \"$PASSWORD\"}" $url/session
curl -sb cookies.txt $url/stations/1/now
```

## Erreurs

Une erreur contient toujours `message`, en anglais. Une saisie refusée (422) ajoute `errors`, avec les messages de chaque champ.

| Code | Sens |
|---|---|
| 401 | pas de session |
| 403 | votre rôle ne le permet pas |
| 404 | n'existe pas, ou appartient à une autre équipe |
| 409 | une autre opération est en cours, ou une règle l'interdit |
| 419 | jeton `X-XSRF-TOKEN` absent ou périmé |
| 422 | saisie refusée |
| 429 | trop d'essais de connexion |
| 503 | Icecast ou Liquidsoap ne répond pas |

## Sans session

| Requête | Rôle |
|---|---|
| `GET /health` | le serveur répond, et sa version |
| `GET /health/stream` | 200 si chaque station est à l'antenne ou arrêtée volontairement, 503 si l'une devrait s'entendre |
| `GET /health/stream/{station}` | la même chose pour une station |
| `GET /api/session` | qui est connecté, ses équipes et leurs stations, et si le premier compte reste à créer |
| `POST /api/session` | se connecter : `email`, `password`, `remember` |
| `POST /api/setup` | créer le premier compte, avec le `code` du journal |
| `POST /api/registrations` | demander un lien pour créer un compte : `email` |
| `POST /api/password/forgotten` | demander un lien pour changer de mot de passe : `email` |
| `GET /api/links/{token}` | à quoi sert un lien reçu par e-mail |
| `POST /api/links/{token}/account`, `/password` | créer le compte (`name`, `password`), changer le mot de passe (`password`) |
| `GET /api/invitations/{token}` | ce que propose une invitation |
| `POST /api/invitations/{token}/account` | créer un compte et rejoindre l'équipe : `name`, `email`, `password` |

## Pour tous les comptes

| Requête | Rôle |
|---|---|
| `DELETE /api/session` | se déconnecter |
| `PUT /api/password` | changer son mot de passe : `current_password`, `password` |
| `DELETE /api/account` | supprimer son compte : `current_password` |
| `GET`, `POST /api/teams` | ses équipes ; en créer une : `name` |
| `POST /api/invitations/{token}` | rejoindre une équipe |

## Pour les membres d'une équipe

| Requête | Rôle |
|---|---|
| `GET /api/teams/{team}` | membres, et invitations en attente pour les administrateurs |
| `DELETE /api/teams/{team}/membership` | quitter l'équipe |

Les adresses suivantes commencent par `/api/stations/{station}` :

| Requête | Rôle |
|---|---|
| `GET` | réglages de la station, adresse du flux, accès des DJ |
| `GET /now` | antenne, morceau en cours, titres à venir (`upcoming`), clock, prochaine interruption, nombre d'auditeurs |
| `GET /events` | la même chose à chaque changement (server-sent events) |
| `GET /history` | morceaux passés, par pages ; filtres `from`, `to` (jours de la station, inclus), `kind`, `per_page` (500 au plus) |
| `GET /simulation` | ce qui passerait à partir de maintenant, sans rien changer : `days`, 1 à 7. Éditeurs, 10 requêtes par minute ; 409 si une autre simulation tourne |
| `GET /engine` | état du flux |
| `POST /engine/skip` | passer au morceau suivant |
| `PUT /upcoming/{id}` | remplacer un titre à venir : `{"track_id": 12}` |
| `DELETE /upcoming/{id}` | retirer un titre à venir |
| `DELETE /upcoming` | refaire la liste des titres à venir |
| `GET /tracks` | bibliothèque : `category`, `search`, `state`, `outside`, `sort`, `descending`, `page`, `per_page` |
| `GET`, `PATCH`, `DELETE /tracks/{id}` | un morceau : `title`, `artist`, `album`, `genre`. `DELETE` efface aussi le fichier du serveur, sans retour possible |
| `POST`, `DELETE /tracks/{id}/cover` | choisir une pochette (`image`), la retirer |
| `PUT /tracks/{id}/points` | points de mixage, en millisecondes : `start`, `intro`, `next`, `end`. `null` efface un point ; un point absent reprend la suggestion (`points_found`) |
| `GET /tracks/{id}/waveform` | forme d'onde : un octet par tranche de 20 ms |
| `GET /tracks/{id}/excerpt` | un extrait en WAV, au volume de l'antenne : `from` et `length` en millisecondes, 90 s au plus |
| `GET /tracks/{id}/file` | le fichier tel quel, entier ou par parties (`Range`) |
| `PUT /tracks/{id}/periods` | quand une publicité peut passer : `periods`, liste de `starts_on`, `ends_on`, `days`, `hours` (`starts_at`, `ends_at`) |
| `GET`, `POST /library/scan` | état de l'analyse du dossier, ou en lancer une |
| `POST /library/files` | envoyer des fichiers audio (`files[]`, `category`), 500 Mo au plus par requête |
| `DELETE /library/files` | effacer des fichiers du serveur, sans retour possible : `track_ids` |
| `POST /library/usage` | les playlists et les interruptions qui utilisent des fichiers : `track_ids` |
| `GET`, `PUT /library/categories` | nombre de fichiers par catégorie ; en déplacer : `track_ids`, `category` |
| `GET`, `POST /playlists` | playlists ; en créer une : `name`, `category` |
| `GET`, `PATCH`, `DELETE /playlists/{id}` | une playlist |
| `PUT`, `POST /playlists/{id}/tracks` | remplacer sa liste, ou y ajouter : `track_ids` |
| `GET`, `POST /clocks` | clocks ; en créer une : `name`, `color` (1 à 8), `steps` |
| `GET`, `PUT`, `DELETE /clocks/{id}` | une clock |
| `GET`, `POST /slots` | planning ; ajouter un créneau : `clock_id`, `days`, `starts_at`, `ends_at`, `on_time` |
| `PUT`, `DELETE /slots/{id}` | un créneau |
| `GET`, `POST /interruptions` | interruptions ; en créer une, voir plus bas |
| `GET`, `PUT`, `DELETE /interruptions/{id}` | une interruption |
| `PUT /interruptions/order` | leur ordre à la même heure : `ids` |
| `POST /interruptions/preview` | passages des 7 prochains jours, combien n'auraient rien à diffuser et, avec `ads`, ce qui passerait au prochain |
| `GET /interruptions/missed` | les 50 dernières non diffusées ; `reason` vaut `live` ou `empty` |
| `GET`, `POST /podcasts` | podcasts suivis ; suivre avec `url`, `keep` (épisodes à garder, `null` : tous) et `days` (jours de diffusion, `null` : sans limite) |
| `POST /podcasts/preview` | titre, image et derniers épisodes d'un flux : `url` |
| `GET`, `PUT`, `DELETE /podcasts/{podcast}` | épisodes, réglages (`keep`, `days`), arrêt ; `?episodes=true` supprime aussi les fichiers et la playlist |
| `POST /podcasts/{podcast}/check` | relire le flux maintenant |
| `POST /podcasts/{podcast}/playlist` | refaire la playlist supprimée |
| `GET`, `POST /remote-files` | fichiers venus d'une adresse ; ajouter avec `url`, `title`, `every` (minutes entre deux vérifications, 5 à 1440, `null` : jamais), `starts_on` et `ends_on` |
| `PUT`, `DELETE /remote-files/{file}` | changer `url` et `every` ; ne plus suivre, le fichier reste |
| `POST /remote-files/{file}/check` | vérifier maintenant |
| `GET /statistics` | audience : `from`, `to`, `unit` |
| `GET /statistics/programming` | morceaux, playlists et créneaux : `from`, `to` |
| `GET /statistics/live` | qui écoute en ce moment, arrivées et départs des 6 dernières heures |

Le champ `cover` d'un fichier, d'une station ou du titre en cours est le nom d'une image : `/covers/{cover}.jpg` (800 pixels au plus) ou `/covers/{cover}-small.jpg` (160). Ces adresses sont publiques, comme `/stations/{station}/cover`, qui renvoie vers la pochette du titre en cours.

Les catégories sont `music`, `jingle`, `podcast`, `ad` et `filler` (comblage, sans playlist). Dans l'historique, `kind` prend les mêmes valeurs, ou `live`.

Le champ `reason` d'un passage dit pourquoi il a été choisi. `rule` vaut `shuffle`, `order`, `latest`, `hand` (choisi à la main), `interruption` ou `filler`. `clock`, `step` et `playlist` disent d'où il vient, `heard_at` son passage précédent, `eased` les écarts de rotation raccourcis (secondes restantes) et `room` les secondes libres avant l'heure pile, quand elles ont compté.

Dans `GET /tracks`, `state` vaut `playable`, `missing` ou `error`, et pour les publicités et les chroniques `upcoming`, `current` ou `over`.

Une étape de clock contient `playlist_id`, `count` et `mode` (`shuffle`, `sequential` ou `latest`).

Une interruption contient `name`, `active`, `days`, `starts_at`, `on_time` (`true` : coupe le titre en cours), soit `track_id`, soit `playlist_id` avec `count` et `mode`, soit `ads` (`true`) avec `max_seconds` (10 à 3600, sans compter l'intro ni l'extro), et au besoin `every` avec `until`, `intro_id`, `outro_id`, `bed_id` (fond sonore) avec `bed_below` (6 à 40 dB sous les voix, par défaut celui de la station), `bed_ahead` (0 à 30 secondes où il joue seul avant le contenu) et `bed_around` (`true` : aussi sous l'intro et l'extro). `public` vaut `true` par défaut ; `false` la retire du planning de l'[API publique](api-publique.md#planning).

Dans un créneau ou une période, `days` va de 0 (lundi) à 6 (dimanche), et les heures se comptent en minutes depuis minuit.

## Pour les administrateurs d'une équipe

| Requête | Rôle |
|---|---|
| `PATCH /api/teams/{team}` | renommer |
| `PATCH`, `DELETE /api/teams/{team}/members/{member}` | changer un `role` (`owner`, `admin`, `editor`), retirer quelqu'un |
| `POST /api/teams/{team}/invitations` | inviter : `role`, et `email` pour envoyer le lien. Le `token` du lien n'est donné qu'une fois |
| `DELETE /api/teams/{team}/invitations/{invitation}` | annuler une invitation |
| `POST /api/teams/{team}/stations` | ouvrir une station : `name`, `timezone`, `mount` |
| `PATCH`, `DELETE /api/stations/{station}` | régler, supprimer une station |
| `POST`, `DELETE /api/stations/{station}/cover` | image de la station (`image`) |
| `POST /api/stations/{station}/engine/start`, `/stop` | mettre à l'antenne, couper |
| `GET`, `PUT /api/stations/{station}/directory` | ce que le flux dit aux [annuaires](annuaires.md) : `listing` (`off`, `listed`, `hidden`). La description (`website`, `genres`, `country`, `languages`) se règle avec la station, par `PATCH` ; son logo public est `GET /stations/{station}/logo.jpg` |
| `/api/stations/{station}/djs` | DJ |

Supprimer une équipe (`DELETE /api/teams/{team}`) est réservé aux propriétaires.

## Pour l'administrateur du serveur

| Requête | Rôle |
|---|---|
| `GET`, `PATCH /api/server` | qui peut créer un compte : `registration` (`closed`, `invitation`, `open`) |
| `/api/users` | comptes de l'interface |
